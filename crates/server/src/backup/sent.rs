//! A backup that is sent to the program instead of lying in a file that it can read, as in `restore - < site.tar`.
//!
//! In a container, a file that somebody copied into the volume belongs to another user, and the image has no shell to
//! change that with. Whoever sends the file needs nothing but `docker run -i`.
//!
//! Checking a backup and restoring it reads it twice, so it's kept in a file meanwhile. That one has no name, so it's
//! gone when the program ends, also when the program is killed.

use std::fs::File;
use std::io::{self, IsTerminal as _, Read as _, Seek as _, Write as _};
use std::path::Path;

use laravel::str::uuid7;

use super::place;

/// The name that stands for it, as in most programs.
pub const NAME: &str = "-";
/// Enough to know whether it's a backup, before the disk is filled with something else.
const FIRST: u64 = 128 * 1024;

/// Begin to receive, in a file in `folder`. The error is for people.
pub fn first_part(folder: &Path) -> Result<File, String> {
    if io::stdin().is_terminal() {
        return Err("Nothing is sent. Add the backup at the end, as in `restore - < site.tar`.".into());
    }
    let begin = || {
        place::private_folder(folder)?;
        let mut file = without_a_name(folder)?;
        io::copy(&mut io::stdin().lock().take(FIRST), &mut file).map(|_| file)
    };
    begin().map_err(|error| {
        format!(
            "The backup must lie in `{}` while it's checked, and that doesn't work: {error}. Nothing was changed.",
            folder.display()
        )
    })
}

/// So much of the disk stays free for whoever else needs it, such as a database that is in use there.
const RESERVE: u64 = 50_000_000;
const PIECE: u64 = 1 << 20;

/// Receive all that is left, after what [`first_part`] took. The error is for people.
///
/// Nobody knows how much comes. It stops before the disk is full, because other programs may need to write there.
pub fn the_rest(file: &mut File, folder: &Path) -> Result<(), String> {
    receive(&mut io::stdin().lock(), file, folder, || place::free(folder))
}

fn receive(
    from: &mut impl io::Read,
    to: &mut File,
    folder: &Path,
    free: impl Fn() -> Option<u64>,
) -> Result<(), String> {
    let failed = |error: io::Error| format!("The backup couldn't be received: {error}. Nothing was changed.");
    let mut received = to.seek(io::SeekFrom::End(0)).map_err(failed)?;
    let mut piece = Vec::new();
    loop {
        piece.clear();
        if from.take(PIECE).read_to_end(&mut piece).map_err(failed)? == 0 {
            return Ok(());
        }
        if let Some(free) = free()
            && free < RESERVE + PIECE
        {
            return Err(format!(
                "There isn't enough room on the disk for this backup. It stopped after {}, because only {} are free in \
                 `{}`, and about {} must stay free for other programs. Nothing was changed.",
                place::size(received),
                place::size(free),
                folder.display(),
                place::size(RESERVE),
            ));
        }
        to.write_all(&piece).map_err(failed)?;
        received += piece.len() as u64;
    }
}

fn without_a_name(folder: &Path) -> io::Result<File> {
    let path = folder.join(format!(".{}.receiving", uuid7().simple()));
    let file = place::private_file(&path)?;
    place::remove(&path)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;

    use super::{PIECE, RESERVE, receive};

    #[test]
    fn it_stops_before_the_disk_is_full() {
        let folder = Path::new("/a/site");
        let sent = vec![7; 3 * PIECE as usize + 5];
        let receive = |free: Option<u64>| {
            let mut file = tempfile::tempfile().unwrap();
            let left = Cell::new(free);
            // Each piece takes some.
            let free = || left.replace(left.get().map(|free| free - PIECE));
            let done = receive(&mut &sent[..], &mut file, folder, free);
            (done, file.metadata().unwrap().len())
        };
        let all = sent.len() as u64;
        assert_eq!(receive(None), (Ok(()), all));
        let mut small = tempfile::tempfile().unwrap();
        super::receive(&mut &b""[..], &mut small, folder, || Some(0)).unwrap();
        assert_eq!(receive(Some(RESERVE + 6 * PIECE)), (Ok(()), all));
        let (done, received) = receive(Some(RESERVE + 2 * PIECE));
        let problem = done.unwrap_err();
        assert!(
            problem.contains("about 50 MB must stay free") && problem.contains("/a/site"),
            "{problem}"
        );
        assert_eq!(received, 2 * PIECE);
    }
}
