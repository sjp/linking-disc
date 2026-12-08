//! Small helpers shared by the commands.

use std::fs::DirEntry;
use std::io;
use std::path::Path;

/// Lists the entries of the directory at `path`, sorted by file name.
///
/// The operating system returns directory entries in an unspecified order, so every
/// directory listing goes through this function to keep output deterministic. File
/// names are compared as raw OS strings, which is byte order on Unix.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "no command lists directories yet")
)]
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn entries_are_sorted_by_file_name() {
        let dir = std::env::temp_dir().join(format!(
            "linking-disc-sorted-dir-entries-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        for name in ["b", "a", "C", "c", "a.txt", "B"] {
            fs::write(dir.join(name), b"").unwrap();
        }

        let names: Vec<_> = sorted_dir_entries(&dir)
            .unwrap()
            .iter()
            .map(|entry| entry.file_name().into_string().unwrap())
            .collect();
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(names, ["B", "C", "a", "a.txt", "b", "c"]);
    }
}
