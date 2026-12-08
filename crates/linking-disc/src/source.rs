//! Finding and identifying the source disc image.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use ld_cache::fs::sorted_dir_entries;
use ld_source::InputIdentity;

/// Directory searched for the image when `--source` is not given.
pub const DEFAULT_SOURCE_DIR: &str = "source";

/// The source image chosen for this run.
#[derive(Debug)]
#[expect(dead_code, reason = "no command reads the source image yet")]
pub struct Source {
    pub path: PathBuf,
    /// What the image was identified as. Outputs built from an unknown image
    /// (`!identity.is_known()`) are unverified and must be marked as such.
    pub identity: InputIdentity<'static>,
}

/// Finds the image (`path`, or the single `.iso` in [`DEFAULT_SOURCE_DIR`]) and
/// identifies it. An unknown image is an error unless `allow_unknown` is set, in which
/// case a warning is printed.
pub fn open(path: Option<&Path>, allow_unknown: bool) -> Result<Source> {
    let path = match path {
        Some(path) => path.to_owned(),
        None => find_default(Path::new(DEFAULT_SOURCE_DIR))?,
    };
    let identity = ld_source::identify(&path)
        .with_context(|| format!("cannot read the source image {}", path.display()))?;
    if let InputIdentity::Unknown { size, sha256 } = &identity {
        let summary = format!(
            "unknown source image {}\n  size:    {size} bytes\n  SHA-256: {sha256}",
            path.display()
        );
        if !allow_unknown {
            bail!(
                "{summary}\n\
                 Reproducible output is only promised for known disc images. Check that \
                 this is the intended image, or rerun with --allow-unknown-input to use it \
                 anyway; outputs will then be marked unverified."
            );
        }
        eprintln!("warning: {summary}\nwarning: outputs will be marked unverified");
    }
    Ok(Source { path, identity })
}

/// The single `.iso` file (any case) directly in `dir`.
fn find_default(dir: &Path) -> Result<PathBuf> {
    let entries = sorted_dir_entries(dir).with_context(|| {
        format!(
            "cannot list {}; put the disc image there or pass --source <path>",
            dir.display()
        )
    })?;
    let mut isos = Vec::new();
    for entry in entries {
        let path = entry.path();
        let is_iso = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("iso"));
        if is_iso && entry.file_type()?.is_file() {
            isos.push(path);
        }
    }
    match isos.as_slice() {
        [] => bail!(
            "no .iso file in {}; put the disc image there or pass --source <path>",
            dir.display()
        ),
        [path] => Ok(path.clone()),
        many => bail!(
            "several .iso files in {}; choose one with --source <path>:\n  {}",
            dir.display(),
            many.iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join("\n  ")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("linking-disc-source-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn single_iso_is_found_whatever_its_case() {
        let dir = temp_dir("single");
        fs::write(dir.join("notes.txt"), b"").unwrap();
        fs::create_dir(dir.join("dir.iso")).unwrap();
        fs::write(dir.join("Disc.ISO"), b"").unwrap();
        let found = find_default(&dir).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, dir.join("Disc.ISO"));
    }

    #[test]
    fn no_iso_is_an_error() {
        let dir = temp_dir("none");
        let err = find_default(&dir).unwrap_err().to_string();
        fs::remove_dir_all(&dir).unwrap();
        assert!(err.contains("no .iso file"), "{err}");
        assert!(err.contains("--source"), "{err}");
    }

    #[test]
    fn missing_dir_is_an_error() {
        let dir = temp_dir("missing").join("source");
        let err = format!("{:#}", find_default(&dir).unwrap_err());
        assert!(err.contains("--source"), "{err}");
    }

    #[test]
    fn several_isos_are_an_error() {
        let dir = temp_dir("several");
        fs::write(dir.join("b.iso"), b"").unwrap();
        fs::write(dir.join("a.iso"), b"").unwrap();
        let err = find_default(&dir).unwrap_err().to_string();
        fs::remove_dir_all(&dir).unwrap();
        assert!(err.contains("several .iso files"), "{err}");
        assert!(err.find("a.iso") < err.find("b.iso"), "{err}");
    }
}
