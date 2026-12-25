//! How much memory something takes, for the tests: this counts what Rust code asks for and gets in
//! memory and not in a file, on each thread by itself. What
//! the writer of copies takes isn't in it, because that is C.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;

use crate::place::Memory;
use crate::place::tests::in_file;

struct Counting;

#[global_allocator]
static COUNTING: Counting = Counting;

thread_local! {
    static NOW: Cell<i64> = const { Cell::new(0) };
    static MOST: Cell<i64> = const { Cell::new(0) };
}

fn add(bytes: i64) {
    // A thread that ends frees memory after its counters are gone.
    let _ = NOW.try_with(|now| {
        now.set(now.get() + bytes);
        let _ = MOST.try_with(|most| most.set(most.get().max(now.get())));
    });
}

#[allow(clippy::cast_possible_wrap)] // No layout is that large.
fn counted(at: *mut u8, layout: Layout) -> *mut u8 {
    if !in_file(at) {
        add(layout.size() as i64);
    }
    at
}

#[allow(clippy::cast_possible_wrap)] // As above.
// SAFETY: everything is done by what the program has without tests, and counting doesn't allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: whoever calls this keeps the promises that are asked for.
        counted(unsafe { Memory.alloc(layout) }, layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: as above.
        counted(unsafe { Memory.alloc_zeroed(layout) }, layout)
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        if !in_file(at) {
            add(-(layout.size() as i64));
        }
        // SAFETY: as above.
        unsafe { Memory.dealloc(at, layout) }
    }

    // `realloc` is made of the three, so both places count while the bytes move.
}

/// What `work` gives, and the most bytes that it had at once.
pub fn most<T>(work: impl FnOnce() -> T) -> (T, u64) {
    let before = NOW.get();
    MOST.set(before);
    let result = work();
    (result, u64::try_from(MOST.get() - before).unwrap())
}
