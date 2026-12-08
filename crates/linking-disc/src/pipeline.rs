//! The `build` command: every stage from the source image to the DVD-Video disc image.
//!
//! extract → read the stack → navigation graph → lower to the IR → compile the menu
//! program → check it in the `ld-vm` player → encode the stills → author `VIDEO_TS` →
//! write the image. The stages that run external tools go through the work cache, so a
//! second build of the same input is all cache hits.
//!
//! The image is copied to `<out>/linking-disc-<stack>-<standard>.iso`, next to a
//! manifest (`….manifest.json`) that records the input, the pipeline version, the tool
//! versions, what each stage produced and the image's SHA-256.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use ld_cache::{Cache, Digest, ExternalTool, Json};
use ld_compile::{AdjacencyOverrides, Limits, compile};
use ld_dvd::{Backend, DiscMedia, DvdauthorBackend, DvdauthorTools};
use ld_ir::{MediaKind, MediaRef, VideoStandard};
use ld_media::encode_still;
use ld_mohawk::decode_image;
use ld_myst::{NavGraph, Stack, lower_stack, start_card};
use ld_udf::{GenisoimageWriter, ImageWriter};

use crate::PIPELINE_VERSION;
use crate::extract;
use crate::inventory::identity_json;
use crate::source::Source;
use crate::tools::Tools;

/// The `SOURCE_DATE_EPOCH` of every build: 2000-01-01 00:00:00 UTC.
///
/// Every timestamp the tools write (the image's volume and file dates, and anything
/// dvdauthor would date) is this fixed instant, never the time of the build, so the
/// same input always gives the same image. It is a project constant rather than the
/// commit time so that a commit that changes nothing in the output does not change the
/// image either. It must not be 0, which genisoimage takes to mean "now".
pub const SOURCE_DATE_EPOCH: u64 = 946_684_800;

/// The stacks that can be built. Only Myst Island, as stills, for now.
pub const STACKS: [&str; 1] = ["myst"];

/// The directory of the committed adjacency override files, `<stack>.json`, relative
/// to the current directory.
pub const ADJACENCY_OVERRIDES_DIR: &str = "overrides/adjacency";

/// What to build, and where to put it.
#[derive(Debug)]
pub struct Options {
    pub stack: String,
    pub standard: VideoStandard,
    pub out: PathBuf,
}

/// The base name of the output files of a build.
pub fn output_name(stack: &str, standard: VideoStandard) -> String {
    format!("linking-disc-{stack}-{standard}")
}

/// Reports the time each stage took, on stderr.
struct Progress {
    started: Instant,
    stage: Instant,
}

impl Progress {
    #[allow(
        clippy::disallowed_methods,
        reason = "only timing for the progress output, which never reaches a file"
    )]
    fn new() -> Self {
        let now = Instant::now();
        Progress {
            started: now,
            stage: now,
        }
    }

    /// Prints `stage: message (time)` and starts timing the next stage.
    #[allow(
        clippy::disallowed_methods,
        reason = "only timing for the progress output, which never reaches a file"
    )]
    fn done(&mut self, stage: &str, message: impl AsRef<str>) {
        let now = Instant::now();
        let seconds = now.duration_since(self.stage).as_secs_f64();
        eprintln!("{stage}: {} ({seconds:.1} s)", message.as_ref());
        self.stage = now;
    }

    fn total_seconds(&self) -> f64 {
        self.stage.duration_since(self.started).as_secs_f64()
    }
}

/// The pinned tools a build runs.
struct BuildTools {
    ffmpeg: ExternalTool,
    spumux: ExternalTool,
    dvdauthor: ExternalTool,
    genisoimage: ExternalTool,
}

impl BuildTools {
    fn get(tools: &Tools) -> Result<Self> {
        Ok(BuildTools {
            ffmpeg: tools.get("ffmpeg")?,
            spumux: tools.get("spumux")?,
            dvdauthor: tools.get("dvdauthor")?,
            genisoimage: tools.get("genisoimage")?,
        })
    }

    fn to_json(&self) -> Json {
        let tool = |t: &ExternalTool| {
            Json::object()
                .with("version", t.version())
                .with("pinned", t.matches())
        };
        Json::object()
            .with("dvdauthor", tool(&self.dvdauthor))
            .with("ffmpeg", tool(&self.ffmpeg))
            .with("genisoimage", tool(&self.genisoimage))
            .with("spumux", tool(&self.spumux))
    }
}

/// One entry of the manifest's `stages`, in pipeline order: a cached stage by its cache
/// key, an in-process one by the SHA-256 of what it produced.
fn stage(name: &str, field: &str, digest: Digest) -> Json {
    Json::object()
        .with("stage", name)
        .with(field, digest.to_string())
}

/// Builds the disc image described by `options` from `source`, with the work cache in
/// `work`. Progress goes to stderr; the output paths to stdout.
pub fn run(source: &Source, tools: &Tools, work: &Path, options: &Options) -> Result<()> {
    let name = options.stack.to_ascii_lowercase();
    if !STACKS.contains(&name.as_str()) {
        bail!(
            "cannot build the stack {name:?}: only {} can be built for now",
            STACKS.join(", ")
        );
    }
    let standard = options.standard;
    let tools = BuildTools::get(tools)?;
    // The tools run in cache entries, on files of other entries: their paths must not
    // be relative to the current directory.
    let work =
        &std::path::absolute(work).with_context(|| format!("cannot resolve {}", work.display()))?;
    let cache = Cache::new(work);
    let mut progress = Progress::new();
    let mut stages = Vec::new();

    let extracted = extract::ensure(source, work)?;
    stages.push(stage(
        "extract",
        "cache_key",
        extract::stage_run(source).key(),
    ));
    progress.done("extract", extracted.summary());

    let mut archive = extract::open_archive(&extracted.entry, &name)?;
    let start = start_card(&name).expect("every buildable stack has a start card");
    let stack =
        Stack::read(&name, &mut archive).with_context(|| format!("cannot read {name}.dat"))?;
    let graph = NavGraph::build(&stack, start)?;
    let lowering = lower_stack(&stack, &graph, &mut archive)
        .with_context(|| format!("cannot lower {name}"))?;
    let disc = &lowering.disc;
    stages.push(stage(
        "lower",
        "output_sha256",
        Digest::of_bytes(disc.to_json().as_bytes()),
    ));
    let r = &lowering.report;
    progress.done(
        "lower",
        format!(
            "{} cards reachable from {start}: {} scenes, {} buttons, {} stills",
            graph.reachable.len(),
            r.scenes,
            r.buttons,
            lowering.stills.len()
        ),
    );

    let (overrides, overrides_digest) = adjacency_overrides(&name)?;
    let program = compile(disc, &overrides, standard, &Limits::DVDAUTHOR)
        .with_context(|| format!("cannot compile {name} for {standard}"))?;
    let menus = program.menus().count();
    stages.push(stage(
        "compile",
        "output_sha256",
        Digest::of_bytes(program.to_json().as_bytes()),
    ));
    progress.done(
        "compile",
        format!(
            "{menus} menus in {} titlesets for {standard}{}",
            program.titlesets.len(),
            if overrides_digest.is_some() {
                ", with adjacency overrides"
            } else {
                ""
            }
        ),
    );

    let report = ld_vm::check(&program, &ld_vm::Options::default());
    if !report.passed() {
        for finding in &report.findings {
            eprintln!("check: {finding}");
        }
        bail!(
            "the menu program fails the navigation checks with {} finding(s)",
            report.findings.len()
        );
    }
    let longest = report.paths.iter().map(|p| p.keys.len()).max().unwrap_or(0);
    progress.done(
        "check",
        format!("every menu and button reachable; at most {longest} key presses to a menu"),
    );

    let mut stills = BTreeMap::new();
    let mut still_keys = Vec::new();
    let mut still_bytes = 0;
    for (hash, image) in &lowering.stills {
        let data = archive
            .read(image.tag, image.id)
            .with_context(|| format!("cannot read {} {}", image.tag, image.id))?;
        let decoded = decode_image(&data)
            .with_context(|| format!("cannot decode {} {}", image.tag, image.id))?;
        let encoded = encode_still(&cache, &tools.ffmpeg, &decoded, standard)
            .with_context(|| format!("cannot encode {} {}", image.tag, image.id))?;
        let still = MediaRef {
            hash: *hash,
            kind: MediaKind::Still,
        };
        still_keys.push(encoded.key.to_string());
        still_bytes += encoded.bytes;
        stills.insert(still, encoded.path);
    }
    // One key for all the stills: the SHA-256 of their keys in still order, one per line.
    stages.push(stage(
        "stills",
        "cache_key",
        Digest::of_bytes(still_keys.join("\n").as_bytes()),
    ));
    progress.done(
        "stills",
        format!("{} stills, {still_bytes} bytes", stills.len()),
    );

    let backend = DvdauthorBackend::new(
        cache.clone(),
        DvdauthorTools {
            ffmpeg: tools.ffmpeg.clone(),
            spumux: tools.spumux.clone(),
            dvdauthor: tools.dvdauthor.clone(),
        },
        SOURCE_DATE_EPOCH,
    );
    let video_ts = backend
        .author(&program, &DiscMedia::new(disc, stills))
        .context("cannot author VIDEO_TS")?;
    stages.push(stage(ld_dvd::DVDAUTHOR_STAGE, "cache_key", video_ts.key));
    progress.done("author", format!("VIDEO_TS in {}", video_ts.dir.display()));

    let writer = GenisoimageWriter::new(cache, tools.genisoimage.clone(), SOURCE_DATE_EPOCH)?;
    let image = writer
        .write_image(&video_ts.dir)
        .context("cannot write the disc image")?;
    stages.push(stage(ld_udf::STAGE, "cache_key", image.key));
    progress.done("image", format!("{}", image.path.display()));

    let base = output_name(&name, standard);
    let iso_name = format!("{base}.iso");
    let (size, sha256) = copy_out(&image.path, &options.out, &iso_name)?;
    let manifest = Json::object()
        .with("input", identity_json(&source.identity))
        .with("verified", source.identity.is_known())
        .with("pipeline_version", PIPELINE_VERSION)
        .with("stack", name.as_str())
        .with("standard", standard.name())
        .with("source_date_epoch", SOURCE_DATE_EPOCH)
        .with(
            "adjacency_overrides_sha256",
            overrides_digest.map_or(Json::Null, |d| Json::from(d.to_string())),
        )
        .with("tools", tools.to_json())
        .with("stages", Json::Array(stages))
        .with(
            "disc",
            Json::object()
                .with("scenes", disc.scenes.len() as u64)
                .with("menus", menus as u64)
                .with("titlesets", program.titlesets.len() as u64),
        )
        .with(
            "output",
            Json::object()
                .with("file", iso_name.as_str())
                .with("size", size)
                .with("sha256", sha256.to_string()),
        );
    let manifest_path = options.out.join(format!("{base}.manifest.json"));
    fs::write(&manifest_path, manifest.to_pretty_string())
        .with_context(|| format!("cannot write {}", manifest_path.display()))?;
    progress.done("output", format!("{size} bytes, SHA-256 {sha256}"));

    if !source.identity.is_known() {
        eprintln!("warning: built from an unknown source image; the output is unverified");
    }
    eprintln!("built in {:.1} s", progress.total_seconds());
    println!("{}", options.out.join(&iso_name).display());
    println!("{}", manifest_path.display());
    Ok(())
}

/// The adjacency overrides of `stack` from [`ADJACENCY_OVERRIDES_DIR`], and the
/// SHA-256 of the file, or no overrides if there is no file.
fn adjacency_overrides(stack: &str) -> Result<(AdjacencyOverrides, Option<Digest>)> {
    let path = Path::new(ADJACENCY_OVERRIDES_DIR).join(format!("{stack}.json"));
    if !path.exists() {
        return Ok((AdjacencyOverrides::default(), None));
    }
    let text =
        fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
    let overrides = AdjacencyOverrides::from_json(&text)
        .with_context(|| format!("cannot parse {}", path.display()))?;
    Ok((overrides, Some(Digest::of_bytes(text.as_bytes()))))
}

/// Copies the image at `from` to `<out>/<name>`, through a temporary file renamed into
/// place, and returns its size and SHA-256.
fn copy_out(from: &Path, out: &Path, name: &str) -> Result<(u64, Digest)> {
    fs::create_dir_all(out).with_context(|| format!("cannot create {}", out.display()))?;
    let to = out.join(name);
    let partial = out.join(format!("{name}.partial"));
    fs::copy(from, &partial).with_context(|| format!("cannot write {}", partial.display()))?;
    let file =
        File::open(&partial).with_context(|| format!("cannot read {}", partial.display()))?;
    let (sha256, size) =
        Digest::of_reader(file).with_context(|| format!("cannot read {}", partial.display()))?;
    fs::rename(&partial, &to).with_context(|| format!("cannot write {}", to.display()))?;
    Ok((size, sha256))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_is_the_start_of_2000_and_genisoimage_accepts_it() {
        // 30 years of 365 days and 7 leap days (1972, …, 1996), in seconds.
        assert_eq!(SOURCE_DATE_EPOCH, (30 * 365 + 7) * 86_400);
        assert!((1..=ld_udf::MAX_EPOCH).contains(&SOURCE_DATE_EPOCH));
    }

    #[test]
    fn output_names_carry_stack_and_standard() {
        assert_eq!(
            output_name("myst", VideoStandard::Ntsc),
            "linking-disc-myst-ntsc"
        );
    }
}
