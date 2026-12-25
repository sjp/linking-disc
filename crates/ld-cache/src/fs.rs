//! File system helpers: sorted directory listings, which keep output deterministic, and
//! renames that work on every platform.

use std::fs::DirEntry;
use std::io;
use std::path::Path;
#[cfg(windows)]
use std::time::Duration;

/// Lists the entries of the directory at `path`, sorted by file name.
///
/// The operating system returns directory entries in an unspecified order, so every
/// directory listing goes through this function to keep output deterministic. File
/// names are compared as raw OS strings, which is byte order on Unix.
pub fn sorted_dir_entries(path: &Path) -> io::Result<Vec<DirEntry>> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the entries are sorted before they are returned"
    )]
    let entries = std::fs::read_dir(path)?;
    let mut entries = entries.collect::<io::Result<Vec<_>>>()?;
    entries.sort_by_key(DirEntry::file_name);
    Ok(entries)
}

/// Renames `from`, a file or directory just written, to `to`.
///
/// On Windows a file, or a directory holding one, cannot be renamed while another program
/// has the file open, and virus scanners open new files for a moment. There the rename is
/// tried again for up to about a second, unless `to` is a directory, which is never
/// replaced and so is no passing state.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    for _ in 0..20 {
        match std::fs::rename(from, to) {
            Err(e) if is_held_open(&e) && !to.is_dir() => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
    std::fs::rename(from, to)
}

/// Whether `error` is one Windows gives for a file that another program has open.
#[cfg(windows)]
fn is_held_open(error: &io::Error) -> bool {
    const ERROR_ACCESS_DENIED: i32 = 5;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    matches!(
        error.raw_os_error(),
        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_rename_replaces_a_file_but_not_a_directory_with_files() {
        let dir = ld_testkit::ScratchDir::new("ld-cache-rename");
        fs::write(dir.join("new"), b"new").unwrap();
        fs::write(dir.join("old"), b"old").unwrap();
        rename(&dir.join("new"), &dir.join("old")).unwrap();
        assert_eq!(fs::read(dir.join("old")).unwrap(), b"new");
        assert!(!dir.join("new").exists());

        for name in ["from", "to"] {
            fs::create_dir(dir.join(name)).unwrap();
            fs::write(dir.join(name).join(name), b"").unwrap();
        }
        rename(&dir.join("from"), &dir.join("to")).unwrap_err();
        assert!(dir.join("from/from").exists());
        assert!(dir.join("to/to").exists());
        rename(&dir.join("from"), &dir.join("elsewhere")).unwrap();
        assert!(dir.join("elsewhere/from").exists());
    }

    #[test]
    fn entries_are_sorted_by_file_name() {
        let dir = ld_testkit::ScratchDir::new("ld-cache-sorted-dir-entries");
        // No two differ only in case: they would be one file on Windows and macOS.
        for name in ["d", "a", "C", "b", "a.txt", "E"] {
            fs::write(dir.join(name), b"").unwrap();
        }

        let names: Vec<_> = sorted_dir_entries(&dir)
            .unwrap()
            .iter()
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();

        assert_eq!(names, ["C", "E", "a", "a.txt", "b", "d"]);
    }
}
