//! The `extract` command: copy the files later stages need out of the source image
//! into the work cache.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result, bail};
use ld_cache::{Cache, Digest, Entry, StageRun};
use ld_mohawk::Archive;
use ld_source::SourceIso;

use crate::source::Source;

/// Name of the stage in the work cache.
const STAGE: &str = "extract";

/// Bump whenever the extracted files or their layout change for the same image.
const STAGE_VERSION: u32 = 1;

/// The cache run that extracts `source`.
pub fn stage_run(source: &Source) -> StageRun {
    StageRun::new(STAGE, STAGE_VERSION).input("source", Digest(source.identity.sha256().0))
}

/// Extracts `source` into the cache under `work` and prints where it is.
pub fn run(source: &Source, work: &Path) -> Result<()> {
    let extracted = ensure(source, work)?;
    println!("{}", extracted.describe());
    Ok(())
}

/// The extract stage's entry, and whether it was already in the cache.
pub struct Extracted {
    pub entry: Entry,
    /// The number of files extracted by this run, or `None` if the entry was already in
    /// the cache.
    pub extracted: Option<usize>,
}

impl Extracted {
    /// A one-line report of what happened.
    pub fn describe(&self) -> String {
        format!("extract: {}", self.summary())
    }

    /// What happened, without the stage name.
    pub fn summary(&self) -> String {
        match self.extracted {
            None => format!("up to date in {}", self.entry.dir().display()),
            Some(n) => format!("{n} files in {}", self.entry.dir().display()),
        }
    }
}

/// Extracts `source` into the cache under `work`, unless it is already there.
pub fn ensure(source: &Source, work: &Path) -> Result<Extracted> {
    let cache = Cache::new(work);
    let run = stage_run(source);
    if let Some(entry) = cache.lookup(&run)? {
        return Ok(Extracted {
            entry,
            extracted: None,
        });
    }

    let mut iso = SourceIso::open(&source.path)
        .with_context(|| format!("cannot read the source image {}", source.path.display()))?;
    let selection = iso.extraction()?;
    if !selection.missing_archives.is_empty() {
        let missing = selection.missing_archives.join(", ");
        if source.identity.is_known() {
            bail!("archives missing from a known source image: {missing}");
        }
        eprintln!("warning: archives missing from the source image: {missing}");
    }

    let mut pending = cache.begin(&run)?;
    iso.extract_to(&selection.files, &pending.files_dir())?;
    for file in &selection.files {
        pending.describe_file(
            &file.output_path,
            "original_path",
            file.source_path.as_str(),
        );
    }
    Ok(Extracted {
        entry: pending.commit()?,
        extracted: Some(selection.files.len()),
    })
}

/// Whether the extract stage's `entry` has the archive `<stack>.dat`.
pub fn has_archive(entry: &Entry, stack: &str) -> bool {
    entry.files_dir().join(format!("{stack}.dat")).is_file()
}

/// Opens the archive `<stack>.dat` of the extract stage's `entry`.
pub fn open_archive(entry: &Entry, stack: &str) -> Result<Archive<BufReader<File>>> {
    let path = entry.files_dir().join(format!("{stack}.dat"));
    if !path.is_file() {
        bail!("no archive {stack}.dat was extracted from the source image");
    }
    let file = File::open(&path).with_context(|| format!("cannot open {}", path.display()))?;
    Archive::open(BufReader::new(file)).with_context(|| format!("cannot read {}", path.display()))
}
