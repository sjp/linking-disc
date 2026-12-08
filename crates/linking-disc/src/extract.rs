//! The `extract` command: copy the files later stages need out of the source image
//! into the work cache.

use std::path::Path;

use anyhow::{Context, Result, bail};
use ld_cache::{Cache, Digest, StageRun};
use ld_source::SourceIso;

use crate::source::Source;

/// Name of the stage in the work cache.
const STAGE: &str = "extract";

/// Bump whenever the extracted files or their layout change for the same image.
const STAGE_VERSION: u32 = 1;

/// The cache run that extracts `source`.
fn stage_run(source: &Source) -> StageRun {
    StageRun::new(STAGE, STAGE_VERSION).input("source", Digest(source.identity.sha256().0))
}

/// Extracts `source` into the cache under `work`, unless it is already there.
pub fn run(source: &Source, work: &Path) -> Result<()> {
    let cache = Cache::new(work);
    let run = stage_run(source);
    if let Some(entry) = cache.lookup(&run)? {
        println!("extract: up to date in {}", entry.dir().display());
        return Ok(());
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
    let entry = pending.commit()?;
    println!(
        "extract: {} files in {}",
        selection.files.len(),
        entry.dir().display()
    );
    Ok(())
}
