//! Choosing the files that later stages need, and copying them out of the image.
//!
//! The selection is an explicit list, not "everything on the disc": the Mohawk
//! archives in [`ARCHIVES`] and every QuickTime movie under [`MOVIE_DIR`]. Installer and
//! runtime files (`*.exe`, `*.dll`, `*.cab`, `DIRECTX/`, `msreg/`, …) and the plain
//! text `lang.dat` and `os.dat` are left out.
//!
//! Output paths are the image paths in lower case, so later stages do not depend on the
//! case used on the disc.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::Path;

use crate::{Error, Extent, Result, SourceIso, fold_case};

/// The Mohawk archives, by path in the image (case is ignored).
pub const ARCHIVES: [&str; 10] = [
    "MYST.DAT",
    "CHANNEL.DAT",
    "MECHAN.DAT",
    "SELEN.DAT",
    "STONE.DAT",
    "DUNNY.DAT",
    "CREDITS.DAT",
    "INTRO.DAT",
    "SYSTEM.DAT",
    "Help.dat",
];

/// Directory, at the top of the image, whose movies are extracted at any depth.
pub const MOVIE_DIR: &str = "QTW";

/// File name extension of the movies (case is ignored).
pub const MOVIE_EXTENSION: &str = "mov";

/// One file to extract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extraction {
    /// Path in the image, as listed.
    pub source_path: String,
    /// Path relative to the output directory: `source_path` in lower case.
    pub output_path: String,
    /// Where the file's data lies in the image.
    pub extent: Extent,
}

impl Extraction {
    /// The file size in bytes.
    pub fn size(&self) -> u64 {
        u64::from(self.extent.length)
    }
}

/// What [`SourceIso::extraction`] selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selection {
    /// The files to extract, sorted by output path.
    pub files: Vec<Extraction>,
    /// Entries of [`ARCHIVES`] that are not in the image.
    pub missing_archives: Vec<&'static str>,
}

impl<R: Read + Seek> SourceIso<R> {
    /// Selects the files to extract: each of [`ARCHIVES`] that is present, and every
    /// file under [`MOVIE_DIR`] with the [`MOVIE_EXTENSION`].
    ///
    /// Fails if a selected path is [ambiguous](Error::Ambiguous) when case is ignored,
    /// since the outputs would then collide.
    pub fn extraction(&self) -> Result<Selection> {
        let mut files = BTreeMap::new();
        let mut missing_archives = Vec::new();
        for archive in ARCHIVES {
            match self.find_file(archive) {
                Ok(entry) => add(&mut files, &entry.path, entry.extent)?,
                Err(Error::NotFound(_)) => missing_archives.push(archive),
                Err(e) => return Err(e),
            }
        }
        let prefix = format!("{}/", fold_case(MOVIE_DIR));
        let suffix = format!(".{}", fold_case(MOVIE_EXTENSION));
        for entry in self.files() {
            let folded = fold_case(&entry.path);
            if folded.starts_with(&prefix) && folded.ends_with(&suffix) {
                add(&mut files, &entry.path, entry.extent)?;
            }
        }
        Ok(Selection {
            files: files.into_values().collect(),
            missing_archives,
        })
    }

    /// Copies the selected files into `dir`, creating subdirectories as needed. Files
    /// already in `dir` are overwritten.
    pub fn extract_to(&mut self, files: &[Extraction], dir: &Path) -> Result<()> {
        for file in files {
            let dest = dir.join(&file.output_path);
            let write_err = |source| Error::Extract {
                path: dest.clone(),
                source,
            };
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(write_err)?;
            }
            let mut out = File::create(&dest).map_err(write_err)?;
            let mut reader = self.open_extent(file.extent)?;
            let copied = io::copy(&mut reader, &mut out).map_err(write_err)?;
            if copied != file.size() {
                return Err(Error::Io(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("{} ends early in the image", file.source_path),
                )));
            }
            out.flush().map_err(write_err)?;
        }
        Ok(())
    }
}

fn add(files: &mut BTreeMap<String, Extraction>, path: &str, extent: Extent) -> Result<()> {
    let output_path = fold_case(path);
    if let Some(other) = files.get(&output_path) {
        if other.source_path != path {
            let mut matches = vec![other.source_path.clone(), path.to_owned()];
            matches.sort();
            return Err(Error::Ambiguous {
                path: output_path,
                matches,
            });
        }
        return Ok(());
    }
    files.insert(
        output_path.clone(),
        Extraction {
            source_path: path.to_owned(),
            output_path,
            extent,
        },
    );
    Ok(())
}
