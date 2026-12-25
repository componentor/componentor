//! A place on the disk for what doesn't fit in memory.
//!
//! **Why there is an allocator here.** Some kinds of files can only be read as a whole. A photo of 50 megapixels can then
//! need 600 MB, and a small server has 512. Nobody's photo is refused for that: the largest pieces are kept in a file
//! instead, and the system moves them in and out of memory as they are used. It's slower, and it works. The readers come
//! from others and ask for memory as every program does, with no way to say where it is. The allocator is the one place
//! where that can be decided for all of them.
//!
//! **Only a program that makes one picture uses it** (see `worker`). In the server itself, and in every other program,
//! it passes each question on to the system and does nothing else: [`limit`] was never called there, so there is no
//! limit and no [`Place`].
//!
//! **Why it's safe.** Every piece comes from the system: from its allocator, or from `mmap`, which gives an address that
//! nobody else has. `mmap` only promises that a piece begins with a page, so whoever wants more than that gets it from
//! the system's allocator. Each piece in a file has a part of the file to itself for as long as it lives, and `ALL`
//! remembers it, also when it outlives the picture. A place can be used once, so two readers never think that they have
//! the same file to themselves. The file has no name, so nobody else can open it and make it shorter. The room that it
//! needs is taken on the disk before it's used, because a disk that is full in the middle would stop the program. If
//! that happens all the same, it's only this program that stops.
//!
//! **It's also a ceiling.** Whatever isn't in a file is counted, however small it is, and more than the limit isn't given
//! out. So a file that lies about itself, in a way that nobody thought of, ends its own program and nothing else. The
//! writer of copies is C and asks the system by itself. On Linux, the system counts that too (see `alone`).
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fs::File;
use std::os::fd::{AsRawFd as _, RawFd};
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicIsize, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

/// Smaller pieces always stay in memory.
const LARGE: usize = 1 << 20;
/// Pieces begin at a multiple of this in the file. It's a multiple of the pages of every system that we know.
const STEP: usize = 1 << 16;
/// No system has smaller pages, so in memory every piece begins at a multiple of this.
const PAGE: usize = 1 << 12;
/// So many pieces can be in files at the same time. A reader has a handful.
const PIECES: usize = 64;
/// The most that one picture has on the disk.
const MOST: usize = 2_000_000_000;
/// What is left free on the disk for everything else, such as the database.
const LEFT_FREE: u64 = 500_000_000;

/// The most bytes that this program may have in memory. Zero when nobody watches over it.
static LIMIT: AtomicIsize = AtomicIsize::new(0);
/// How many it has, since there is a limit. What it had before isn't counted, so it can be less than nothing.
static TAKEN: AtomicIsize = AtomicIsize::new(0);

/// From now on, this program may have so many bytes in memory, and can have a [`Place`].
pub fn limit(bytes: u64) {
    LIMIT.store(isize::try_from(bytes).unwrap_or(isize::MAX).max(1), Ordering::Relaxed);
}

/// Count `bytes` more in memory, if there is room for them.
fn take_memory(bytes: usize) -> bool {
    let limit = LIMIT.load(Ordering::Relaxed);
    if limit == 0 {
        return true;
    }
    #[allow(clippy::cast_possible_wrap)] // No layout is that large.
    let bytes = bytes as isize;
    let has_room = TAKEN.fetch_add(bytes, Ordering::Relaxed).saturating_add(bytes) <= limit;
    if !has_room {
        TAKEN.fetch_sub(bytes, Ordering::Relaxed);
    }
    has_room
}

fn give_memory_back(bytes: usize) {
    if LIMIT.load(Ordering::Relaxed) != 0 {
        #[allow(clippy::cast_possible_wrap)] // As above.
        TAKEN.fetch_sub(bytes as isize, Ordering::Relaxed);
    }
}

#[cfg(not(test))]
#[global_allocator]
static MEMORY: Memory = Memory;

/// The system's allocator, with a limit, and files for what is too large.
pub struct Memory;

/// A piece of memory whose contents are in a file.
#[derive(Clone, Copy)]
struct Piece {
    address: usize,
    /// In the file, both in steps of [`STEP`].
    from: usize,
    length: usize,
    /// Which [`Place`] it's in.
    place: u64,
}

const NONE: Piece = Piece {
    address: 0,
    from: 0,
    length: 0,
    place: 0,
};

/// Every piece that is in a file. One can outlive its place, and be freed on another thread.
static ALL: Mutex<[Piece; PIECES]> = Mutex::new([NONE; PIECES]);
/// How many there are, so that nobody asks for the lock when there are none.
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// What a thread that works in a place knows about it.
#[derive(Clone, Copy)]
struct Working {
    place: u64,
    file: RawFd,
    folder: RawFd,
    length: usize,
    /// From here on, nothing was written to the file yet, so it's all zeros.
    untouched: usize,
    in_memory: usize,
    /// How much of that is left.
    left: usize,
}

thread_local! {
    static WORKING: Cell<Option<Working>> = const { Cell::new(None) };
}

/// Room for one picture, on the disk. It's used up when it's worked in.
pub struct Place {
    file: File,
    /// Some disks, such as those that a container shares with a Mac, say nothing about a file without a name. So the
    /// folder is asked how much room there is.
    folder: File,
    length: usize,
}

impl Place {
    /// Take `bytes` of room in `folder`, which can be none at all for now. `None` when it isn't there, when that folder
    /// is itself in memory, or when this program does more than make one picture.
    pub fn new(folder: &Path, bytes: u64) -> Option<Self> {
        if LIMIT.load(Ordering::Relaxed) == 0 && !cfg!(test) {
            return None;
        }
        let length = usize::try_from(bytes).ok()?.checked_next_multiple_of(STEP)?;
        let file = tempfile::tempfile_in(folder).ok()?;
        let folder = File::open(folder).ok()?;
        grow(file.as_raw_fd(), folder.as_raw_fd(), 0, length).then_some(Self { file, folder, length })
    }

    /// Do `work` with at most `in_memory` bytes of large pieces in memory, and the others here.
    pub fn work<T>(self, in_memory: u64, work: impl FnOnce() -> T) -> T {
        /// Also when the work panics.
        struct Over(Option<Working>);
        impl Drop for Over {
            fn drop(&mut self) {
                WORKING.set(self.0);
            }
        }
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let in_memory = usize::try_from(in_memory).unwrap_or(usize::MAX);
        let _over = Over(WORKING.replace(Some(Working {
            place: NEXT.fetch_add(1, Ordering::Relaxed),
            file: self.file.as_raw_fd(),
            folder: self.folder.as_raw_fd(),
            length: self.length,
            untouched: 0,
            in_memory,
            left: in_memory,
        })));
        work()
    }
}

/// Whether a folder is on a real disk with enough room. What is written to some folders for temporary files stays in
/// memory, and that would be worse than nothing.
fn is_on_disk(folder: RawFd, bytes: u64) -> bool {
    let mut about = std::mem::MaybeUninit::<libc::statfs>::zeroed();
    // SAFETY: the folder is open, and the system fills in what it says. Zeros are fine too.
    let about = unsafe {
        if libc::fstatfs(folder, about.as_mut_ptr()) != 0 {
            return false;
        }
        about.assume_init()
    };
    #[cfg(target_os = "linux")]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // The kinds have 32 bits.
    if matches!(about.f_type as u32, 0x0102_1994 | 0x8584_58f6) {
        return false;
    }
    #[cfg(target_os = "linux")]
    let block = if about.f_frsize > 0 {
        about.f_frsize
    } else {
        about.f_bsize
    };
    #[cfg(not(target_os = "linux"))]
    let block = about.f_bsize;
    #[allow(clippy::unnecessary_cast, clippy::cast_sign_loss)] // It isn't the same kind of number on every system.
    let free = (about.f_bavail as u64).saturating_mul(block as u64);
    free >= bytes.saturating_add(LEFT_FREE)
}

/// Make the file longer, with room on the disk for all of it. It asks the system and nobody else, so the allocator can
/// use it.
fn grow(file: RawFd, folder: RawFd, from: usize, to: usize) -> bool {
    let more = to - from;
    to <= MOST && is_on_disk(folder, more as u64) && (more == 0 || take(file, from, more))
}

#[cfg(target_os = "linux")]
fn take(file: RawFd, from: usize, more: usize) -> bool {
    let (Ok(from), Ok(more)) = (from.try_into(), more.try_into()) else {
        return false;
    };
    // SAFETY: it only takes numbers, and the file is open.
    unsafe { libc::posix_fallocate(file, from, more) == 0 }
}

#[cfg(target_os = "macos")]
fn take(file: RawFd, from: usize, more: usize) -> bool {
    let (Ok(to), Ok(more)) = (libc::off_t::try_from(from + more), libc::off_t::try_from(more)) else {
        return false;
    };
    let mut room = libc::fstore_t {
        fst_flags: libc::F_ALLOCATEALL,
        fst_posmode: libc::F_PEOFPOSMODE,
        fst_offset: 0,
        fst_length: more,
        fst_bytesalloc: 0,
    };
    // SAFETY: the file is open, and the system only writes to `room`.
    unsafe { libc::fcntl(file, libc::F_PREALLOCATE, &raw mut room) != -1 && libc::ftruncate(file, to) == 0 }
}

/// A new piece in the file of the place where this thread works, and whether it's all zeros. `None` when the thread
/// doesn't work in one, when there is room in memory, or when there is no more on the disk. Then it counts as memory.
fn piece(layout: Layout) -> Option<(*mut u8, bool)> {
    let mut working = WORKING.try_with(Cell::get).ok()??;
    if layout.size() <= working.left {
        working.left -= layout.size();
        WORKING.set(Some(working));
        return None;
    }
    let length = layout.size().checked_next_multiple_of(STEP)?;
    if layout.align() > PAGE {
        return None;
    }
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    let from = gap(&all, &working, length);
    let slot = all.iter_mut().find(|piece| piece.address == 0)?;
    if from + length > working.length {
        if !grow(working.file, working.folder, working.length, from + length) {
            return None;
        }
        working.length = from + length;
        WORKING.set(Some(working));
    }
    // SAFETY: a new piece of memory at an address that the system chooses, from a part of the file that is there.
    let address = unsafe {
        libc::mmap(
            ptr::null_mut(),
            length,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            working.file,
            libc::off_t::try_from(from).ok()?,
        )
    };
    if address == libc::MAP_FAILED {
        return None;
    }
    *slot = Piece {
        address: address.addr(),
        from,
        length,
        place: working.place,
    };
    COUNT.fetch_add(1, Ordering::Release);
    let zeros = from >= working.untouched;
    working.untouched = working.untouched.max(from + length);
    WORKING.set(Some(working));
    Some((address.cast(), zeros))
}

/// Where in the file there is room for so many bytes: the first gap between its pieces that is long enough. It can be
/// at the end, where the file isn't that long yet.
fn gap(all: &[Piece; PIECES], working: &Working, length: usize) -> usize {
    let mine = || {
        all.iter()
            .filter(|piece| piece.address != 0 && piece.place == working.place)
    };
    let mut from = 0;
    loop {
        let to = from + length;
        // The end of whatever is in the way. Each time around, one piece is passed, so it ends.
        match mine().find(|piece| piece.from < to && from < piece.from + piece.length) {
            Some(piece) => from = piece.from + piece.length,
            None => return from,
        }
    }
}

/// Free the piece at `address`, if it's in a file.
fn free(address: *mut u8) -> bool {
    if COUNT.load(Ordering::Acquire) == 0 {
        return false;
    }
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(piece) = all.iter_mut().find(|piece| piece.address == address.addr()) else {
        return false;
    };
    // SAFETY: it's a piece from `piece`, of this length, and whoever frees it doesn't use it any more.
    unsafe { libc::munmap(address.cast(), piece.length) };
    *piece = NONE;
    COUNT.fetch_sub(1, Ordering::Release);
    true
}

/// Whether what is at `address` is in a file.
fn is_in_file(address: *mut u8) -> bool {
    COUNT.load(Ordering::Acquire) != 0 && {
        let all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
        all.iter().any(|piece| piece.address == address.addr())
    }
}

fn is_working() -> bool {
    WORKING.try_with(|working| working.get().is_some()).unwrap_or(false)
}

/// Large pieces that are freed make room in memory for the next ones.
fn freed(bytes: usize) {
    let _ = WORKING.try_with(|working| {
        if let Some(mut now) = working.get() {
            now.left = now.left.saturating_add(bytes).min(now.in_memory);
            working.set(Some(now));
        }
    });
}

/// What `take` gives, if there is room in memory for so many bytes. Otherwise it's nothing, as the system says it.
fn counted(bytes: usize, take: impl FnOnce() -> *mut u8) -> *mut u8 {
    if !take_memory(bytes) {
        return ptr::null_mut();
    }
    let taken = take();
    if taken.is_null() {
        give_memory_back(bytes);
    }
    taken
}

// SAFETY: a piece is either from the system's allocator, which keeps all the promises, or one that `mmap` made for
// nobody else, which is as long as asked for and begins with a page, as far as anybody asked for that. `ALL` says which
// of the two it is. Nothing here panics, and what takes a lock allocates nothing large while it has it.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() >= LARGE
            && let Some((piece, _)) = piece(layout)
        {
            return piece;
        }
        // SAFETY: whoever calls this keeps the promises that the system asks for.
        counted(layout.size(), || unsafe { System.alloc(layout) })
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if layout.size() >= LARGE
            && let Some((piece, zeros)) = piece(layout)
        {
            if !zeros {
                // SAFETY: it was just made, and is at least so long.
                unsafe { piece.write_bytes(0, layout.size()) };
            }
            return piece;
        }
        // SAFETY: as above.
        counted(layout.size(), || unsafe { System.alloc_zeroed(layout) })
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        if layout.size() >= LARGE {
            if free(at) {
                return;
            }
            freed(layout.size());
        }
        give_memory_back(layout.size());
        // SAFETY: as above, and it isn't in a file.
        unsafe { System.dealloc(at, layout) }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let is_large = layout.size() >= LARGE || size >= LARGE;
        if !is_large || !(is_working() || is_in_file(at)) {
            // SAFETY: as above, and it isn't in a file.
            let again = || unsafe { System.realloc(at, layout, size) };
            if size > layout.size() {
                return counted(size - layout.size(), again);
            }
            let again = again();
            if !again.is_null() {
                give_memory_back(layout.size() - size);
            }
            return again;
        }
        // SAFETY: the new size isn't zero and fits, as the caller promises. The two pieces are apart, and what they
        // both have is copied before the old one is freed.
        unsafe {
            let new = self.alloc(Layout::from_size_align_unchecked(size, layout.align()));
            if !new.is_null() {
                ptr::copy_nonoverlapping(at, new, layout.size().min(size));
                self.dealloc(at, layout);
            }
            new
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::hint::black_box;

    use super::{Place, STEP, is_in_file};

    pub fn in_file(address: *mut u8) -> bool {
        is_in_file(address)
    }

    fn is_in(piece: &mut [u8]) -> bool {
        is_in_file(piece.as_mut_ptr())
    }

    /// Where the tests are built, which is on a disk.
    fn place(bytes: u64) -> Place {
        let folder = std::env::current_exe().unwrap();
        Place::new(folder.parent().unwrap(), bytes).expect("there is no room on the disk")
    }

    #[test]
    fn only_what_does_not_fit_in_memory_is_in_the_file() {
        let (mut first, mut second, mut small) = place(20_000_000).work(5_000_000, || {
            let mut first = black_box(vec![1_u8; 4_000_000]);
            let mut second = black_box(vec![2_u8; 4_000_000]);
            let mut small = black_box(vec![3_u8; 1_000]);
            assert_eq!(
                [is_in(&mut first), is_in(&mut second), is_in(&mut small)],
                [false, true, false]
            );
            drop(first);
            // There is room in memory again.
            let mut first = black_box(vec![4_u8; 4_500_000]);
            assert!(!is_in(&mut first));
            (first, second, small)
        });
        // They can outlive the place, and be freed anywhere.
        assert!(is_in(&mut second));
        assert!(second.iter().all(|byte| *byte == 2));
        assert_eq!((first.pop(), small.pop()), (Some(4), Some(3)));
        std::thread::spawn(move || drop(second)).join().unwrap();
        let mut after = black_box(vec![5_u8; 40_000_000]);
        assert!(!is_in(&mut after));
    }

    #[test]
    fn room_in_the_file_is_used_again_and_is_empty_when_it_should_be() {
        let step = STEP as u64;
        place(step * 48).work(0, || {
            let size = STEP * 16;
            for _ in 0..5 {
                let mut pieces: Vec<_> = (0..3_u8).map(|_| black_box(vec![0_u8; size])).collect();
                assert!(pieces.iter_mut().all(|piece| is_in(piece)));
                assert!(pieces.iter().flatten().all(|byte| *byte == 0));
                // There was no more room in the file, so it's longer now.
                assert!(is_in(&mut black_box(vec![7_u8; size])));
                for (number, piece) in (1..).zip(&mut pieces) {
                    piece.fill(number);
                }
                pieces.remove(1);
                let mut middle = black_box(vec![0_u8; size]);
                assert!(is_in(&mut middle) && middle.iter().all(|byte| *byte == 0));
                assert!(pieces[0].iter().all(|byte| *byte == 1) && pieces[1].iter().all(|byte| *byte == 3));
            }
        });
    }

    #[test]
    fn a_piece_that_grows_keeps_what_it_has() {
        place(60_000_000).work(3_000_000, || {
            let mut growing = Vec::new();
            for number in 0..5_000_000_u32 {
                growing.push(number);
            }
            assert!(growing.iter().zip(0..).all(|(one, number)| *one == number));
            assert!(is_in_file(growing.as_mut_ptr().cast()));
            growing.truncate(100);
            growing.shrink_to_fit();
            assert!(!is_in_file(growing.as_mut_ptr().cast()));
            assert!(growing.iter().zip(0..).all(|(one, number)| *one == number));
        });
    }

    #[test]
    fn what_nobody_counted_on_is_not_in_memory_either() {
        place(0).work(1_000_000, || {
            let mut pieces: Vec<_> = (0..20_u8).map(|number| black_box(vec![number; 3_000_000])).collect();
            assert!(pieces.iter_mut().all(|piece| is_in(piece)));
            assert!(
                pieces
                    .iter()
                    .zip(0..)
                    .all(|(piece, number)| piece.iter().all(|byte| *byte == number))
            );
        });
    }

    /// The system promises only that a piece begins with a page.
    #[test]
    fn a_piece_that_must_begin_at_a_larger_step_is_in_memory() {
        use std::alloc::{GlobalAlloc as _, Layout};
        place(20_000_000).work(0, || {
            for align in [1, 4_096, 8_192, 65_536, 1 << 21] {
                let layout = Layout::from_size_align(3_000_000, align).unwrap();
                // SAFETY: it's written to once, and freed as it was taken.
                unsafe {
                    let piece = super::Memory.alloc(layout);
                    assert!(!piece.is_null() && piece.addr().is_multiple_of(align));
                    assert_eq!(is_in_file(piece), align <= 4_096, "{align}");
                    piece.write_bytes(1, layout.size());
                    super::Memory.dealloc(piece, layout);
                }
            }
        });
    }

    #[test]
    fn a_panic_ends_the_work_in_the_place() {
        let place = place(10_000_000);
        let work = std::panic::AssertUnwindSafe(|| place.work(0, || panic!("on purpose")));
        assert!(std::panic::catch_unwind(work).is_err());
        assert!(!is_in(&mut black_box(vec![1_u8; 5_000_000])));
    }

    #[test]
    fn there_is_no_place_without_a_folder_or_with_more_than_the_disk_has() {
        let folder = std::env::temp_dir();
        assert!(Place::new(&folder.join("this-is-not-there"), 1_000).is_none());
        assert!(Place::new(&folder, 1 << 60).is_none());
        #[cfg(target_os = "linux")]
        assert!(Place::new(std::path::Path::new("/dev/shm"), 1_000).is_none());
    }
}
