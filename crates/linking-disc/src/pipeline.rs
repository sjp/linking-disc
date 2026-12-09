//! The `build` command: every stage from the source image to the DVD-Video disc image.
//!
//! extract → read the stack → navigation graph → lower to the IR → compile the menu
//! program → check it in the `ld-vm` player → encode the stills → author `VIDEO_TS`
//! (natively, or with dvdauthor for comparison) → write the image. The stages that run
//! external tools go through the work cache, so a second build of the same input is all
//! cache hits.
//!
//! The image is copied to `<out>/linking-disc-<stack>-<standard>.iso`, next to a
//! manifest (`….manifest.json`) that records the input, the pipeline version, the tool
//! versions, what each stage produced and the image's SHA-256, and to the shortest key
//! sequence from first play to every menu (`….paths.txt`), as the `ld-vm` check found
//! them, and to the report on the general parameter registers (`….registers.json`):
//! what each is for, and where each state variable is kept.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use image::RgbImage;
use ld_cache::fs::sorted_dir_entries;
use ld_cache::{Cache, Digest, ExternalTool, Json};
use ld_compile::{AdjacencyOverrides, Limits, allocate, compile};
use ld_dvd::{Backend, DiscMedia, DvdauthorBackend, DvdauthorTools, NativeBackend};
use ld_ir::{MediaKind, MediaRef, VideoStandard};
use ld_media::{Layer, Line, composite, draw_lines, encode_still};
use ld_mohawk::{Archive, decode_image};
use ld_myst::{ImageRef, NavGraph, Stack, Still, lower_stack, start_card};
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

/// How `VIDEO_TS` is authored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Authoring {
    /// Natively, by `ld-dvd`'s own muxer and IFO writer, under the native limits.
    #[default]
    Native,
    /// With spumux and dvdauthor, under dvdauthor's limits; kept to compare the two.
    Dvdauthor,
}

impl Authoring {
    /// The limits the program is compiled under for this backend.
    fn limits(self) -> Limits {
        match self {
            Authoring::Native => Limits::NATIVE,
            Authoring::Dvdauthor => Limits::DVDAUTHOR,
        }
    }
}

/// What to build, and where to put it.
#[derive(Debug)]
pub struct Options {
    pub stack: String,
    pub standard: VideoStandard,
    pub out: PathBuf,
    pub authoring: Authoring,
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
    genisoimage: ExternalTool,
    /// `spumux` and `dvdauthor`, for authoring with dvdauthor only.
    dvdauthor: Option<(ExternalTool, ExternalTool)>,
}

impl BuildTools {
    fn get(tools: &Tools, authoring: Authoring) -> Result<Self> {
        Ok(BuildTools {
            ffmpeg: tools.get("ffmpeg")?,
            genisoimage: tools.get("genisoimage")?,
            dvdauthor: match authoring {
                Authoring::Native => None,
                Authoring::Dvdauthor => Some((tools.get("spumux")?, tools.get("dvdauthor")?)),
            },
        })
    }

    fn to_json(&self) -> Json {
        let tool = |t: &ExternalTool| {
            Json::object()
                .with("version", t.version())
                .with("pinned", t.matches())
        };
        let mut json = Json::object();
        if let Some((_, dvdauthor)) = &self.dvdauthor {
            json = json.with("dvdauthor", tool(dvdauthor));
        }
        json = json
            .with("ffmpeg", tool(&self.ffmpeg))
            .with("genisoimage", tool(&self.genisoimage));
        if let Some((spumux, _)) = &self.dvdauthor {
            json = json.with("spumux", tool(spumux));
        }
        json
    }
}

/// What one stage of a build produced, as recorded in the manifest's `stages`: a cached
/// stage's cache key, and the SHA-256 of what the stage produced (all but `extract`,
/// whose output is a copy of files of the identified source image).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageHashes {
    pub stage: String,
    pub cache_key: Option<Digest>,
    pub output_sha256: Option<Digest>,
}

impl StageHashes {
    fn new(stage: &str, cache_key: Option<Digest>, output_sha256: Option<Digest>) -> Self {
        StageHashes {
            stage: stage.to_owned(),
            cache_key,
            output_sha256,
        }
    }

    /// The hashes by field name (`cache_key`, `output_sha256`), the ones the stage has.
    pub fn fields(&self) -> impl Iterator<Item = (&'static str, Digest)> {
        [
            ("cache_key", self.cache_key),
            ("output_sha256", self.output_sha256),
        ]
        .into_iter()
        .filter_map(|(name, digest)| Some((name, digest?)))
    }

    fn to_json(&self) -> Json {
        self.fields().fold(
            Json::object().with("stage", self.stage.as_str()),
            |json, (name, digest)| json.with(name, digest.to_string()),
        )
    }
}

/// A finished build.
#[derive(Debug)]
pub struct Built {
    /// Every stage, in pipeline order.
    pub stages: Vec<StageHashes>,
    /// The disc image, its manifest, the shortest key sequences to its menus and the
    /// register report.
    pub iso: PathBuf,
    pub manifest: PathBuf,
    pub paths: PathBuf,
    pub registers: PathBuf,
    /// The SHA-256 of the image.
    pub sha256: Digest,
}

/// The `build` command: builds the disc image described by `options` from `source`,
/// with the work cache in `work`. Progress goes to stderr; the output paths to stdout.
pub fn run(source: &Source, tools: &Tools, work: &Path, options: &Options) -> Result<()> {
    let built = build(source, tools, work, options)?;
    println!("{}", built.iso.display());
    println!("{}", built.manifest.display());
    println!("{}", built.paths.display());
    println!("{}", built.registers.display());
    Ok(())
}

/// Builds the disc image described by `options` from `source`, with the work cache in
/// `work`, printing progress to stderr.
pub fn build(source: &Source, tools: &Tools, work: &Path, options: &Options) -> Result<Built> {
    let name = options.stack.to_ascii_lowercase();
    if !STACKS.contains(&name.as_str()) {
        bail!(
            "cannot build the stack {name:?}: only {} can be built for now",
            STACKS.join(", ")
        );
    }
    let standard = options.standard;
    let tools = BuildTools::get(tools, options.authoring)?;
    // The tools run in cache entries, on files of other entries: their paths must not
    // be relative to the current directory.
    let work =
        &std::path::absolute(work).with_context(|| format!("cannot resolve {}", work.display()))?;
    let cache = Cache::new(work);
    let mut progress = Progress::new();
    let mut stages = Vec::new();

    let extracted = extract::ensure(source, work)?;
    stages.push(StageHashes::new(
        "extract",
        Some(extract::stage_run(source).key()),
        None,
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
    stages.push(StageHashes::new(
        "lower",
        None,
        Some(Digest::of_bytes(disc.to_json().as_bytes())),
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
    let limits = options.authoring.limits();
    let program = compile(disc, &overrides, standard, &limits)
        .with_context(|| format!("cannot compile {name} for {standard}"))?;
    let registers = allocate(disc, &limits)
        .with_context(|| format!("cannot fit the state of {name} in the registers"))?;
    let menus = program.menus().count();
    stages.push(StageHashes::new(
        "compile",
        None,
        Some(Digest::of_bytes(program.to_json().as_bytes())),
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

    progress.done("registers", registers.summary());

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
    let mut still_hashes = Vec::new();
    let mut still_bytes = 0;
    for (hash, recipe) in &lowering.stills {
        let decoded = render_still(&mut archive, recipe)?;
        let encoded = encode_still(&cache, &tools.ffmpeg, &decoded, standard)
            .with_context(|| format!("cannot encode still {hash}"))?;
        let still = MediaRef {
            hash: *hash,
            kind: MediaKind::Still,
        };
        still_keys.push(encoded.key.to_string());
        still_hashes.push(file_digest(&encoded.path)?.to_string());
        still_bytes += encoded.bytes;
        stills.insert(still, encoded.path);
    }
    // The disc's own screens (the title and pause menus of a disc with state), after
    // the game's stills.
    for screen in &program.screens {
        let encoded = encode_still(&cache, &tools.ffmpeg, &screen.screen.render(), standard)
            .with_context(|| format!("cannot encode the screen {}", screen.screen.heading()))?;
        still_keys.push(encoded.key.to_string());
        still_hashes.push(file_digest(&encoded.path)?.to_string());
        still_bytes += encoded.bytes;
        stills.insert(screen.still, encoded.path);
    }
    // One key and one output hash for all the stills: the SHA-256 of their keys, and of
    // the SHA-256 of their files, in still order (the screens last), one per line.
    stages.push(StageHashes::new(
        "stills",
        Some(Digest::of_bytes(still_keys.join("\n").as_bytes())),
        Some(Digest::of_bytes(still_hashes.join("\n").as_bytes())),
    ));
    progress.done(
        "stills",
        format!("{} stills, {still_bytes} bytes", stills.len()),
    );

    let media = DiscMedia::new(disc, stills);
    let (stage, video_ts) = match &tools.dvdauthor {
        None => (
            ld_dvd::NATIVE_STAGE,
            NativeBackend::new(cache.clone(), tools.ffmpeg.clone()).author(&program, &media),
        ),
        Some((spumux, dvdauthor)) => (
            ld_dvd::DVDAUTHOR_STAGE,
            DvdauthorBackend::new(
                cache.clone(),
                DvdauthorTools {
                    ffmpeg: tools.ffmpeg.clone(),
                    spumux: spumux.clone(),
                    dvdauthor: dvdauthor.clone(),
                },
                SOURCE_DATE_EPOCH,
            )
            .author(&program, &media),
        ),
    };
    let video_ts = video_ts.context("cannot author VIDEO_TS")?;
    stages.push(StageHashes::new(
        stage,
        Some(video_ts.key),
        Some(tree_digest(&video_ts.dir)?),
    ));
    progress.done("author", format!("VIDEO_TS in {}", video_ts.dir.display()));

    let writer = GenisoimageWriter::new(cache, tools.genisoimage.clone(), SOURCE_DATE_EPOCH)?;
    let image = writer
        .write_image(&video_ts.dir)
        .context("cannot write the disc image")?;
    progress.done("image", format!("{}", image.path.display()));

    let base = output_name(&name, standard);
    let iso_name = format!("{base}.iso");
    let (size, sha256) = copy_out(&image.path, &options.out, &iso_name)?;
    stages.push(StageHashes::new(
        ld_udf::STAGE,
        Some(image.key),
        Some(sha256),
    ));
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
        .with(
            "stages",
            Json::Array(stages.iter().map(StageHashes::to_json).collect()),
        )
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
    let paths_path = options.out.join(format!("{base}.paths.txt"));
    fs::write(&paths_path, report.paths_text())
        .with_context(|| format!("cannot write {}", paths_path.display()))?;
    let registers_path = options.out.join(format!("{base}.registers.json"));
    fs::write(&registers_path, registers.to_json())
        .with_context(|| format!("cannot write {}", registers_path.display()))?;
    progress.done("output", format!("{size} bytes, SHA-256 {sha256}"));

    if !source.identity.is_known() {
        eprintln!("warning: built from an unknown source image; the output is unverified");
    }
    eprintln!("built in {:.1} s", progress.total_seconds());
    Ok(Built {
        stages,
        iso: options.out.join(&iso_name),
        manifest: manifest_path,
        paths: paths_path,
        registers: registers_path,
        sha256,
    })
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

/// The SHA-256 of the file at `path`.
/// The picture of a still: its image, with the parts of its layers, then its lines,
/// drawn over it.
fn render_still<R: Read + Seek>(archive: &mut Archive<R>, still: &Still) -> Result<RgbImage> {
    let mut decode = |image: ImageRef| -> Result<RgbImage> {
        let data = archive
            .read(image.tag, image.id)
            .with_context(|| format!("cannot read {} {}", image.tag, image.id))?;
        decode_image(&data).with_context(|| format!("cannot decode {} {}", image.tag, image.id))
    };
    let base = decode(still.base)?;
    if !still.is_composited() {
        return Ok(base);
    }
    let images = still
        .layers
        .iter()
        .map(|layer| decode(layer.image))
        .collect::<Result<Vec<_>>>()?;
    let layers: Vec<Layer<'_>> = still
        .layers
        .iter()
        .zip(&images)
        .map(|(layer, image)| Layer {
            image,
            source: layer.source,
            at: layer.at,
        })
        .collect();
    let mut picture = composite(&base, &layers);
    let lines: Vec<Line> = still
        .lines
        .iter()
        .map(|line| Line {
            from: line.from,
            to: line.to,
            width: line.width,
            colour: line.colour,
        })
        .collect();
    draw_lines(&mut picture, &lines);
    Ok(picture)
}

fn file_digest(path: &Path) -> Result<Digest> {
    let file = File::open(path).with_context(|| format!("cannot read {}", path.display()))?;
    let (digest, _) =
        Digest::of_reader(file).with_context(|| format!("cannot read {}", path.display()))?;
    Ok(digest)
}

/// The SHA-256 of the files under `dir`: of one line per file, in path order, with the
/// file's `/`-separated path relative to `dir` and its SHA-256.
fn tree_digest(dir: &Path) -> Result<Digest> {
    fn walk(dir: &Path, prefix: &str, lines: &mut Vec<String>) -> Result<()> {
        let entries =
            sorted_dir_entries(dir).with_context(|| format!("cannot list {}", dir.display()))?;
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name();
            let rel = format!("{prefix}{}", name.to_string_lossy());
            if entry.file_type()?.is_dir() {
                walk(&path, &format!("{rel}/"), lines)?;
            } else {
                lines.push(format!("{rel} {}", file_digest(&path)?));
            }
        }
        Ok(())
    }
    let mut lines = Vec::new();
    walk(dir, "", &mut lines)?;
    lines.sort();
    Ok(Digest::of_bytes(lines.join("\n").as_bytes()))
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
