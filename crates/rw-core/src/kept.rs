//! Writing the files RW keeps under `.git/rw/` (D-09).
//!
//! Each store keeps its state as whole files: a map revision, a brain, a
//! comment. Two rules hold for all of them, and both are here so that no
//! store has its own version of either.
//!
//! - **A file is written whole.** It is written beside its place, under a
//!   name no other writer has, and moved there. A reader finds the file as
//!   it was or as it is now, never half of it. Two writers never write into
//!   one scratch file, whether they are two processes or two requests to
//!   one server.
//! - **A file that is read, changed and written back is held meanwhile.**
//!   Whoever comes second waits, and makes its change to what the first
//!   wrote. Without that the second writes back what it read before the
//!   first wrote, and the first's change is lost with nothing said.
//!
//! The locks are kept apart from what they hold, in `.git/rw/tmp/locks/`. A
//! change that is refused then leaves its store exactly as it was, with not
//! even a directory made.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Counts this process's writes, so that each has a scratch file of its own.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// A file's directory and name, or an error for a path that has neither.
fn place(path: &Path) -> io::Result<(&Path, String)> {
    match (path.parent(), path.file_name()) {
        (Some(directory), Some(name)) => Ok((directory, name.to_string_lossy().into_owned())),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} names no file in a directory", path.display()),
        )),
    }
}

/// Writes `bytes` as the whole of the file at `path`, making its directory
/// when there is none.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (directory, name) = place(path)?;
    std::fs::create_dir_all(directory)?;
    // The process and a count within it. No store lists a file whose name
    // does not end in `.json`, so a scratch file left by a crash is not read.
    let scratch: PathBuf = directory.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        WRITES.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&scratch, bytes)?;
    std::fs::rename(&scratch, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&scratch);
    })
}

/// The hold on a file, or on a directory of files, while one writer reads,
/// changes and writes back. Dropping it lets the next writer in.
#[derive(Debug)]
pub struct Held {
    _lock: File,
}

/// Where the locks of RW's state are kept, given the directory that state
/// is in: `.git/rw/tmp/locks/`.
pub fn locks_in(state_dir: &Path) -> PathBuf {
    state_dir.join("tmp").join("locks")
}

/// Waits until nobody else holds what `name` names, then holds it.
///
/// `name` says what is held, such as `brains/Ada/branch-feature`. Whatever
/// reads and writes the same state must use the same name. The hold is a
/// lock on an empty file in `locks`, named for it, which stays there
/// afterwards. The operating system drops the lock when its holder ends,
/// however it ends, so a crash leaves nothing held. Readers do not take it:
/// a file is written whole, so they never need to wait.
pub fn hold(locks: &Path, name: &str) -> io::Result<Held> {
    std::fs::create_dir_all(locks)?;
    // One file name, whatever the name holds.
    let mut file = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-') {
            file.push(char::from(byte));
        } else {
            file.push_str(&format!("%{byte:02x}"));
        }
    }
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(locks.join(format!("{file}.lock")))?;
    lock.lock()?;
    Ok(Held { _lock: lock })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_written_whole_and_no_scratch_file_is_left() {
        let scratch = tempfile::tempdir().expect("a temporary directory");
        let path = scratch.path().join("deeper/state.json");
        write_whole(&path, b"one").expect("writable");
        write_whole(&path, b"two, and longer").expect("writable");
        assert_eq!(std::fs::read(&path).expect("readable"), b"two, and longer");
        let names: Vec<_> = std::fs::read_dir(path.parent().expect("a directory"))
            .expect("listable")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        assert_eq!(names, ["state.json"]);
    }

    /// Many writers at once, in one process, to one file. Before each had a
    /// scratch file of its own they wrote into the same one, and a reader
    /// could find two writers' bytes run together.
    #[test]
    fn writers_at_the_same_moment_never_leave_a_mixed_file() {
        let scratch = tempfile::tempdir().expect("a temporary directory");
        let path = scratch.path().join("state.json");
        let texts: Vec<Vec<u8>> =
            (0..8u8).map(|writer| vec![b'a' + writer; 200_000 + usize::from(writer)]).collect();
        std::thread::scope(|scope| {
            for text in &texts {
                scope.spawn(|| {
                    for _ in 0..20 {
                        write_whole(&path, text).expect("writable");
                    }
                });
            }
            scope.spawn(|| {
                for _ in 0..200 {
                    if let Ok(found) = std::fs::read(&path) {
                        assert!(texts.contains(&found), "a reader found a file no writer wrote");
                    }
                }
            });
        });
        assert!(texts.contains(&std::fs::read(&path).expect("readable")));
    }

    /// Read, change, write back: with the file held, no change is lost.
    #[test]
    fn changes_made_at_the_same_moment_are_all_kept_when_the_file_is_held() {
        let scratch = tempfile::tempdir().expect("a temporary directory");
        let path = scratch.path().join("count.json");
        write_whole(&path, b"0").expect("writable");
        let locks = locks_in(scratch.path());
        let add_one = || {
            let _held = hold(&locks, "counts/the one").expect("holdable");
            let count: u32 = String::from_utf8(std::fs::read(&path).expect("readable"))
                .expect("text")
                .parse()
                .expect("a number");
            // Long enough for another writer to read the same number, were
            // nothing holding it out.
            std::thread::sleep(std::time::Duration::from_millis(2));
            write_whole(&path, (count + 1).to_string().as_bytes()).expect("writable");
        };
        std::thread::scope(|scope| {
            for _ in 0..16 {
                scope.spawn(add_one);
            }
        });
        assert_eq!(std::fs::read(&path).expect("readable"), b"16");
        // The lock is apart from what it holds, under one file name.
        assert!(scratch.path().join("tmp/locks/counts%2fthe%20one.lock").is_file());
    }
}
