//! Hidden `debug` subcommands, for looking at decoded data by eye. Their output goes to
//! `work/debug/`, never to a tracked path, since it is derived from the disc.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result, bail};
use ld_mohawk::{Archive, Tag, decode_image};

use crate::extract;
use crate::source::Source;

/// The resource types that hold images.
const IMAGE_TYPES: [Tag; 2] = [Tag(*b"PICT"), Tag(*b"WDIB")];

/// Decodes every `PICT` and `WDIB` of the archive `<stack>.dat` and writes each as
/// `work/debug/images/<stack>/<type>-<id>.png`. Images that do not decode are listed on
/// stderr and skipped.
pub fn dump_images(source: &Source, work: &Path, stack: &str) -> Result<()> {
    let extracted = extract::ensure(source, work)?;
    eprintln!("{}", extracted.describe());

    let stack = stack.to_ascii_lowercase();
    let archive_path = extracted.entry.files_dir().join(format!("{stack}.dat"));
    if !archive_path.is_file() {
        bail!("no archive {stack}.dat was extracted from the source image");
    }
    let file = File::open(&archive_path)
        .with_context(|| format!("cannot open {}", archive_path.display()))?;
    let mut archive = Archive::open(BufReader::new(file))
        .with_context(|| format!("cannot read {}", archive_path.display()))?;

    let out_dir = work.join("debug/images").join(&stack);
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let (mut written, mut failed) = (0usize, 0usize);
    for tag in IMAGE_TYPES {
        for resource in archive.resources(tag).to_vec() {
            let id = resource.id();
            let data = archive
                .read(tag, id)
                .with_context(|| format!("cannot read {tag} {id}"))?;
            match decode_image(&data) {
                Ok(image) => {
                    let path = out_dir.join(format!("{tag}-{id}.png"));
                    image
                        .save_with_format(&path, image::ImageFormat::Png)
                        .with_context(|| format!("cannot write {}", path.display()))?;
                    written += 1;
                }
                Err(e) => {
                    eprintln!("{tag} {id}: {e}");
                    failed += 1;
                }
            }
        }
    }
    println!(
        "{written} images written to {}, {failed} not decoded",
        out_dir.display()
    );
    Ok(())
}
