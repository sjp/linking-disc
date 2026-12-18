//! Hidden `debug` subcommands, for looking at decoded data by eye. Their output goes to
//! `work/debug/`, never to a tracked path, since it is derived from the disc.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result, bail};
use ld_mohawk::{Archive, Tag, decode_image};
use ld_myst::{HandlerIndex, NavGraph, Stack, VariableIndex, lower_stack, start_card};

use crate::extract;
use crate::source::Source;

mod clips;
mod movies;
mod sound_trial;
mod sounds;

pub use clips::encode_movies;
pub use movies::movie_positions;
pub use sound_trial::sound_trial;
pub use sounds::encode_sounds;

/// The resource types that hold images.
const IMAGE_TYPES: [Tag; 2] = [Tag(*b"PICT"), Tag(*b"WDIB")];

/// Decodes every `PICT` and `WDIB` of the archive `<stack>.dat` and writes each as
/// `work/debug/images/<stack>/<type>-<id>.png`. Images that do not decode are listed on
/// stderr and skipped.
pub fn dump_images(source: &Source, work: &Path, stack: &str) -> Result<()> {
    let stack = stack.to_ascii_lowercase();
    let mut archive = open_archive(source, work, &stack)?;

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

/// Builds the navigation graph of the archive `<stack>.dat` from the card `start`, or
/// from the stack's known start card, and writes it as
/// `work/debug/nav-graph/<stack>.json` and `<stack>.dot`.
pub fn nav_graph(source: &Source, work: &Path, stack: &str, start: Option<u16>) -> Result<()> {
    let name = stack.to_ascii_lowercase();
    let Some(start) = start.or_else(|| start_card(&name)) else {
        bail!("the start card of {name} is not known; give one with --start");
    };
    let mut archive = open_archive(source, work, &name)?;
    let stack =
        Stack::read(&name, &mut archive).with_context(|| format!("cannot read {name}.dat"))?;
    let graph = NavGraph::build(&stack, start)?;

    let out_dir = work.join("debug/nav-graph");
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let json = out_dir.join(format!("{name}.json"));
    fs::write(&json, graph.to_json().to_pretty_string())
        .with_context(|| format!("cannot write {}", json.display()))?;
    let dot = out_dir.join(format!("{name}.dot"));
    fs::write(&dot, graph.to_dot()).with_context(|| format!("cannot write {}", dot.display()))?;

    let classes: Vec<String> = graph
        .class_counts()
        .into_iter()
        .map(|(class, count)| format!("{count} {}", class.name()))
        .collect();
    println!(
        "{} cards, {} edges, {} reachable from {start}; hotspots: {}",
        graph.cards.len(),
        graph.edges.len(),
        graph.reachable.len(),
        classes.join(", ")
    );
    println!("written to {} and {}", json.display(), dot.display());
    Ok(())
}

/// Lowers the archive `<stack>.dat` to the IR from the card `start`, or from the
/// stack's known start card, and writes the disc as `work/debug/lower/<stack>.ir.json`
/// and the lowering report as `<stack>.report.json`. Fails if the disc is not valid,
/// after writing both.
pub fn lower(source: &Source, work: &Path, stack: &str, start: Option<u16>) -> Result<()> {
    let name = stack.to_ascii_lowercase();
    let Some(start) = start.or_else(|| start_card(&name)) else {
        bail!("the start card of {name} is not known; give one with --start");
    };
    let mut archive = open_archive(source, work, &name)?;
    let stack =
        Stack::read(&name, &mut archive).with_context(|| format!("cannot read {name}.dat"))?;
    let graph = NavGraph::build(&stack, start)?;
    let lowering = lower_stack(&stack, &graph, &mut archive)
        .with_context(|| format!("cannot lower {name}"))?;

    let out_dir = work.join("debug/lower");
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let ir = out_dir.join(format!("{name}.ir.json"));
    fs::write(&ir, lowering.disc.to_json())
        .with_context(|| format!("cannot write {}", ir.display()))?;
    let report = out_dir.join(format!("{name}.report.json"));
    fs::write(&report, lowering.report.to_json().to_pretty_string())
        .with_context(|| format!("cannot write {}", report.display()))?;

    let r = &lowering.report;
    println!(
        "{} scenes, {} buttons (at most {} on one scene), {} stills, {} dead ends left out",
        r.scenes,
        r.buttons,
        r.max_buttons,
        lowering.stills.len(),
        r.dead_ends.len()
    );
    println!("written to {} and {}", ir.display(), report.display());
    lowering.disc.validate()?;
    Ok(())
}

/// Indexes every use of a game variable in the archive `<stack>.dat` and writes the
/// index as `work/debug/variables/<stack>.json`.
pub fn variables(source: &Source, work: &Path, stack: &str) -> Result<()> {
    let name = stack.to_ascii_lowercase();
    let mut archive = open_archive(source, work, &name)?;
    let stack =
        Stack::read(&name, &mut archive).with_context(|| format!("cannot read {name}.dat"))?;
    let index = VariableIndex::build(&stack);

    let out_dir = work.join("debug/variables");
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let json = out_dir.join(format!("{name}.json"));
    fs::write(&json, index.to_json().to_pretty_string())
        .with_context(|| format!("cannot write {}", json.display()))?;

    println!(
        "{} variables: {} reads, {} writes, {} other; {} read only, {} write only, {} other only",
        index.uses.len(),
        index.reads(),
        index.writes(),
        index.others(),
        index.read_only().len(),
        index.write_only().len(),
        index.other_only().len()
    );
    println!("written to {}", json.display());
    Ok(())
}

/// Indexes every call of an age handler in the archive `<stack>.dat` and writes the index
/// to `work/debug/handlers/<stack>.json`.
pub fn handlers(source: &Source, work: &Path, stack: &str) -> Result<()> {
    let name = stack.to_ascii_lowercase();
    let mut archive = open_archive(source, work, &name)?;
    let stack =
        Stack::read(&name, &mut archive).with_context(|| format!("cannot read {name}.dat"))?;
    let index = HandlerIndex::build(&stack);

    let out_dir = work.join("debug/handlers");
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let json = out_dir.join(format!("{name}.json"));
    fs::write(&json, index.to_json().to_pretty_string())
        .with_context(|| format!("cannot write {}", json.display()))?;

    println!("{} handlers, {} calls", index.calls.len(), index.len());
    println!("written to {}", json.display());
    Ok(())
}

/// Opens the archive `<stack>.dat` of the extract stage output, running the stage first
/// if needed.
fn open_archive(source: &Source, work: &Path, stack: &str) -> Result<Archive<BufReader<File>>> {
    let extracted = extract::ensure(source, work)?;
    eprintln!("{}", extracted.describe());
    extract::open_archive(&extracted.entry, stack)
}
