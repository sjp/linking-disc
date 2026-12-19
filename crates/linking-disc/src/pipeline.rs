//! The `build` command: every stage from the source image to the DVD-Video disc image.
//!
//! extract → read the ages' stacks → navigation graphs → lower the game, with its
//! state, to the IR → compile the menu program and check it in the `ld-vm` player,
//! leaving out the menus no play reaches → encode the stills and clips → author
//! `VIDEO_TS` (natively, or with dvdauthor for comparison) → write the image (natively,
//! or with genisoimage for comparison), if it fits the medium ([`Options::medium`]), and
//! report its bytes by age and part
//! ([`crate::sizes`]). The stages that run external tools go through the work cache,
//! so a second build of the same input is all cache hits.
//!
//! The whole game is built by default; one age alone with `--stack`, for debugging. The
//! image is copied to `<out>/linking-disc-<standard>.iso` (with one age,
//! `<out>/linking-disc-<stack>-<standard>.iso`), next to a
//! manifest (`….manifest.json`) that records the input, the pipeline version, the tool
//! versions, what each stage produced and the image's SHA-256, and to the shortest key
//! sequence from first play to every menu (`….paths.txt`), as the `ld-vm` check found
//! them, and to the report on the general parameter registers (`….registers.json`):
//! what each is for, and where each state variable is kept.

use std::collections::{BTreeMap, BTreeSet, btree_map};
use std::fs::{self, File};
use std::io::{Read, Seek};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use image::{RgbImage, imageops};
use ld_cache::fs::sorted_dir_entries;
use ld_cache::{Cache, Digest, ExternalTool, Json};
use ld_compile::{AdjacencyOverrides, Limits, allocate};
use ld_dvd::{Backend, ClipMedia, DiscMedia, DvdauthorBackend, DvdauthorTools, NativeBackend};
use ld_ir::{MediaKind, MediaRef, SceneId, VideoStandard};
use ld_media::{
    Backdrop, Held, Layer, LayerPart, LayeredClip, Line, MOVIE_QUANTISER, MovieLayer, Screen,
    Sound, composite, draw_lines, encode_clip, encode_held, encode_layered, encode_mixed,
    encode_sound, encode_still,
};
use ld_mohawk::{Archive, Tag, decode_image};
use ld_myst::{
    Age, CARD_SIZE, CUE_FADE_MILLIS, ClipBackdrop, ClipPlace, ClipSound, ClipSpan, Game, ImageRef,
    NavGraph, Stack, Still, end_screens, lower_game_with_movies, lower_stack_with_state,
    start_card,
};
use ld_udf::{GenisoimageWriter, ImageWriter, NativeWriter};
use ld_vm::{FindingKind, Pruned, compile_pruned};
use rayon::prelude::*;

use crate::PIPELINE_VERSION;
use crate::extract;
use crate::inventory::identity_json;
use crate::sizes::{self, Medium, SizeReport};
use crate::source::Source;
use crate::tools::Tools;

/// The `SOURCE_DATE_EPOCH` of every build: 2000-01-01 00:00:00 UTC.
///
/// Every timestamp the tools write (the image's volume and file dates, and anything
/// dvdauthor would date) is this fixed instant, never the time of the build, so the
/// same input always gives the same image. It is a project constant rather than the
/// commit time so that a commit that changes nothing in the output does not change the
/// image either. It must not be 0, which genisoimage, the comparison image writer, takes
/// to mean "now".
pub const SOURCE_DATE_EPOCH: u64 = 946_684_800;

/// The ages of the game, which can each be built alone: Myst Island first, where play
/// starts, then the others in the order of the save code's checkpoints.
pub const STACKS: [&str; 6] = ["myst", "stone", "mechan", "selen", "channel", "dunny"];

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

/// How the disc image is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Imaging {
    /// Natively, by `ld-udf`'s own UDF and ISO 9660 writer.
    #[default]
    Native,
    /// With genisoimage, its output made reproducible; kept to compare the two.
    Genisoimage,
}

/// What to build, and where to put it.
#[derive(Debug)]
pub struct Options {
    /// One age to build alone, or `None` for the whole game.
    pub stack: Option<String>,
    pub standard: VideoStandard,
    pub out: PathBuf,
    pub authoring: Authoring,
    pub imaging: Imaging,
    /// The number of threads the stills and clips are made in. It changes no output.
    pub jobs: NonZeroUsize,
    /// Whether to leave the clips out, as the dvdauthor backend always does.
    pub stills_only: bool,
    /// The medium the image must fit.
    pub medium: Medium,
}

/// The base name of the output files of a build: of the whole game, or of one age.
pub fn output_name(stack: Option<&str>, standard: VideoStandard) -> String {
    match stack {
        Some(stack) => format!("linking-disc-{stack}-{standard}"),
        None => format!("linking-disc-{standard}"),
    }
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
    /// For writing the image with genisoimage only.
    genisoimage: Option<ExternalTool>,
    /// `spumux` and `dvdauthor`, for authoring with dvdauthor only.
    dvdauthor: Option<(ExternalTool, ExternalTool)>,
}

impl BuildTools {
    fn get(tools: &Tools, authoring: Authoring, imaging: Imaging) -> Result<Self> {
        Ok(BuildTools {
            ffmpeg: tools.get("ffmpeg")?,
            genisoimage: match imaging {
                Imaging::Native => None,
                Imaging::Genisoimage => Some(tools.get("genisoimage")?),
            },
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
        json = json.with("ffmpeg", tool(&self.ffmpeg));
        if let Some(genisoimage) = &self.genisoimage {
            json = json.with("genisoimage", tool(genisoimage));
        }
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
    let single = options.stack.as_ref().map(|s| s.to_ascii_lowercase());
    if let Some(name) = &single
        && !STACKS.contains(&name.as_str())
    {
        bail!(
            "cannot build the stack {name:?}: only {} can be built",
            STACKS.join(", ")
        );
    }
    let standard = options.standard;
    let tools_all = tools;
    let tools = BuildTools::get(tools, options.authoring, options.imaging)?;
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

    // The ages: the one asked for, or every age whose archive the image has, with
    // cards.
    let names: Vec<&str> = match &single {
        Some(name) => vec![name.as_str()],
        None => STACKS.to_vec(),
    };
    let mut archives = Vec::new();
    let mut stacks = Vec::new();
    for &name in &names {
        if single.is_none() && !extract::has_archive(&extracted.entry, name) {
            progress.done("read", format!("{name}: no archive, left out"));
            continue;
        }
        let mut archive = extract::open_archive(&extracted.entry, name)?;
        let stack =
            Stack::read(name, &mut archive).with_context(|| format!("cannot read {name}.dat"))?;
        if single.is_none() && stack.cards.is_empty() {
            progress.done("read", format!("{name}: no cards, left out"));
            continue;
        }
        stacks.push(stack);
        archives.push(archive);
    }
    let graphs = stacks
        .iter()
        .map(|stack| {
            let start = start_card(&stack.name).expect("every age has a start card");
            NavGraph::build(stack, start)
                .with_context(|| format!("cannot build the navigation graph of {}", stack.name))
        })
        .collect::<Result<Vec<_>>>()?;
    let game = match single {
        Some(_) => {
            let lowering = lower_stack_with_state(&stacks[0], &graphs[0], &mut archives[0])
                .with_context(|| format!("cannot lower {}", stacks[0].name))?;
            Game {
                disc: lowering.disc.clone(),
                ages: vec![lowering],
            }
        }
        None => {
            let mut ages: Vec<Age<'_, _>> = stacks
                .iter()
                .zip(&graphs)
                .zip(archives.iter_mut())
                .map(|((stack, graph), archive)| Age {
                    stack,
                    graph,
                    archive,
                })
                .collect();
            let qtw = extracted.entry.files_dir().join("qtw");
            let has_movie = |movie: &str| qtw.join(format!("{movie}.mov")).is_file();
            lower_game_with_movies(&mut ages, &has_movie).context("cannot lower the game")?
        }
    };
    let ir = &game.disc;
    stages.push(StageHashes::new(
        "lower",
        None,
        Some(Digest::of_bytes(ir.to_json().as_bytes())),
    ));
    for (lowering, graph) in game.ages.iter().zip(&graphs) {
        let r = &lowering.report;
        progress.done(
            "lower",
            format!(
                "{}: from card {}, {} scenes, {} buttons, {} stills",
                r.stack,
                graph.start,
                r.scenes,
                r.buttons,
                lowering.stills.len()
            ),
        );
    }
    progress.done(
        "lower",
        format!(
            "{} scenes, {} variables, {} checkpoints",
            ir.scenes.len(),
            ir.variables.len(),
            ir.checkpoints.as_ref().map_or(0, |c| c.scenes.len())
        ),
    );

    let built: Vec<&str> = stacks.iter().map(|s| s.name.as_str()).collect();
    let (overrides, overrides_digest) = adjacency_overrides(&built)?;
    let limits = options.authoring.limits();
    let check_options = ld_vm::Options {
        allow: [FindingKind::StateBound].into(),
        end_screens: end_screens(),
        ..ld_vm::Options::default()
    };
    // The dvdauthor backend authors stills only.
    let stills_ir;
    let ir = if options.stills_only || options.authoring == Authoring::Dvdauthor {
        stills_ir = ir.without_clips();
        &stills_ir
    } else {
        ir
    };
    let pruned = compile_pruned(ir, &overrides, standard, &limits, &check_options)
        .with_context(|| format!("cannot compile the disc for {standard}"))?;
    let (disc, program, report) = (&pruned.disc, &pruned.program, &pruned.report);
    let registers =
        allocate(disc, &limits).context("cannot fit the game's state in the registers")?;
    let menus = program.menus().count();
    stages.push(StageHashes::new(
        "compile",
        None,
        Some(Digest::of_bytes(program.to_json().as_bytes())),
    ));
    progress.done(
        "compile",
        format!(
            "{menus} menus{} in {} titlesets for {standard}, compiled {} times{}",
            clip_menus(program),
            program.titlesets.len(),
            pruned.rounds,
            if overrides_digest.is_some() {
                ", with adjacency overrides"
            } else {
                ""
            }
        ),
    );

    progress.done("registers", registers.summary());

    if !report.passed() {
        for finding in &report.findings {
            eprintln!("check: {finding}");
        }
        bail!(
            "the menu program fails the navigation checks with {} finding(s)",
            report.findings.len()
        );
    }
    let bounded = report
        .allowed
        .iter()
        .any(|f| f.kind() == FindingKind::StateBound);
    let longest = report.paths.iter().map(|p| p.keys.len()).max().unwrap_or(0);
    progress.done(
        "check",
        if bounded {
            format!(
                "stopped at {} states: {} menus not reached, none pruned; at most {longest} \
                 key presses to a menu reached",
                report.states,
                report
                    .allowed
                    .iter()
                    .filter(|f| matches!(
                        f.kind(),
                        FindingKind::UnusedMenu | FindingKind::UnreachableMenu
                    ))
                    .count()
            )
        } else {
            format!(
                "{} states; {} menus and {} scenes no play reaches left out; at most \
                 {longest} key presses to a menu",
                report.states,
                pruned.menus_pruned,
                pruned.scenes_pruned.len()
            )
        },
    );
    if bounded {
        eprintln!(
            "warning: the check stopped at its bound of {} states, so the menus it did not \
             reach are kept and not checked",
            check_options.max_states
        );
    }
    if !bounded {
        let mut menus: BTreeMap<SceneId, usize> = BTreeMap::new();
        for (_, m) in program.menus() {
            *menus.entry(m.scene).or_default() += 1;
        }
        for lowering in &game.ages {
            let (kept, before) = lowering.disc.scenes.iter().fold((0, 0), |(k, b), s| {
                (
                    k + menus.get(&s.id).copied().unwrap_or(0),
                    b + pruned.menus_before.get(&s.id).copied().unwrap_or(0),
                )
            });
            progress.done(
                "check",
                format!("{}: {kept} menus of {before} kept", lowering.report.stack),
            );
        }
    }
    let ages = ages_json(&game, &pruned);

    // The stills the program shows, each made from the archive of the first age that
    // has it, in age and hash order, then the disc's own screens (the title and pause
    // menus of a disc with state): chosen in order, made in parallel, gathered in
    // order.
    let shown: BTreeSet<MediaRef> = program.menus().filter_map(|(_, m)| m.still).collect();
    let mut jobs = Vec::new();
    let mut chosen = BTreeSet::new();
    for (age, lowering) in game.ages.iter().enumerate() {
        for (hash, recipe) in &lowering.stills {
            let still = MediaRef {
                hash: *hash,
                kind: MediaKind::Still,
            };
            if shown.contains(&still) && chosen.insert(still) {
                jobs.push((still, StillJob::Card { age, recipe }));
            }
        }
    }
    for screen in &program.screens {
        jobs.push((screen.still, StillJob::Screen(&screen.screen)));
    }
    let age_names: Vec<&str> = stacks.iter().map(|s| s.name.as_str()).collect();
    // ffprobe times the movies some stills draw a picture of.
    let draws_movies = jobs
        .iter()
        .any(|(_, j)| matches!(j, StillJob::Card { recipe, .. } if !recipe.movies.is_empty()));
    let ffprobe = draws_movies.then(|| tools_all.get("ffprobe")).transpose()?;
    let movie_tools = ffprobe.as_ref().map(|ffprobe| (&tools.ffmpeg, ffprobe));
    let encoded = map_in_order(
        options.jobs,
        &jobs,
        || {
            (
                BTreeMap::new(),
                MoviePictures::new(&extracted.entry, movie_tools),
            )
        },
        |(archives, pictures), (still, job)| match job {
            StillJob::Card { age, recipe } => {
                let archive = match archives.entry(*age) {
                    btree_map::Entry::Occupied(e) => e.into_mut(),
                    btree_map::Entry::Vacant(e) => {
                        e.insert(extract::open_archive(&extracted.entry, age_names[*age])?)
                    }
                };
                let decoded = render_still(archive, recipe, pictures)?;
                let encoded = encode_still(&cache, &tools.ffmpeg, &decoded, standard)
                    .with_context(|| format!("cannot encode still {}", still.hash))?;
                Ok((file_digest(&encoded.path)?, encoded))
            }
            StillJob::Screen(screen) => {
                let encoded = encode_still(&cache, &tools.ffmpeg, &screen.render(), standard)
                    .with_context(|| format!("cannot encode the screen {}", screen.heading()))?;
                Ok((file_digest(&encoded.path)?, encoded))
            }
        },
    )
    .context("cannot make the stills")?;
    let mut stills = BTreeMap::new();
    let mut still_keys = Vec::new();
    let mut still_hashes = Vec::new();
    let mut still_bytes = 0;
    for ((still, _), (digest, encoded)) in jobs.iter().zip(encoded) {
        still_keys.push(encoded.key.to_string());
        still_hashes.push(digest.to_string());
        still_bytes += encoded.bytes;
        stills.insert(*still, encoded.path);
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

    let mut media = DiscMedia::new(disc, stills);
    (media.clips, media.sounds) = make_clips(
        &cache,
        tools_all,
        &extracted.entry,
        &game,
        program,
        standard,
        options.jobs,
        &mut stages,
        &mut progress,
    )?;
    let (stage, video_ts) = match &tools.dvdauthor {
        None => (
            ld_dvd::NATIVE_STAGE,
            NativeBackend::new(cache.clone(), tools.ffmpeg.clone()).author(program, &media),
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
            .author(program, &media),
        ),
    };
    let video_ts = video_ts.context("cannot author VIDEO_TS")?;
    stages.push(StageHashes::new(
        stage,
        Some(video_ts.key),
        Some(tree_digest(&video_ts.dir)?),
    ));
    progress.done("author", format!("VIDEO_TS in {}", video_ts.dir.display()));
    // The image holds more than VIDEO_TS: one too large for the medium is not written.
    let video_ts_size = ld_dvd::video_ts_size(&video_ts.dir).context("cannot measure VIDEO_TS")?;
    sizes::check("VIDEO_TS", video_ts_size, options.medium)?;

    let (image_stage, image) = match &tools.genisoimage {
        None => (
            ld_udf::NATIVE_STAGE,
            NativeWriter::new(cache, SOURCE_DATE_EPOCH)?.write_image(&video_ts.dir),
        ),
        Some(genisoimage) => (
            ld_udf::STAGE,
            GenisoimageWriter::new(cache, genisoimage.clone(), SOURCE_DATE_EPOCH)?
                .write_image(&video_ts.dir),
        ),
    };
    let image = image.context("cannot write the disc image")?;
    progress.done("image", format!("{}", image.path.display()));
    let image_size = fs::metadata(&image.path)
        .with_context(|| format!("cannot read {}", image.path.display()))?
        .len();
    sizes::check("image", image_size, options.medium)?;
    let video_ts_bytes =
        ld_dvd::video_ts_bytes(&video_ts.dir).context("cannot measure VIDEO_TS")?;
    let age_scenes: Vec<(&str, BTreeSet<SceneId>)> = game
        .ages
        .iter()
        .map(|l| {
            (
                l.report.stack.as_str(),
                l.disc.scenes.iter().map(|s| s.id).collect(),
            )
        })
        .collect();
    let size_report = SizeReport::new(
        &video_ts_bytes,
        program,
        &age_scenes,
        image_size,
        options.medium,
    );
    for line in size_report.lines() {
        progress.done("size", line);
    }

    let base = output_name(single.as_deref(), standard);
    let iso_name = format!("{base}.iso");
    let (size, sha256) = copy_out(&image.path, &options.out, &iso_name)?;
    stages.push(StageHashes::new(image_stage, Some(image.key), Some(sha256)));
    let manifest = Json::object()
        .with("input", identity_json(&source.identity))
        .with("verified", source.identity.is_known())
        .with("pipeline_version", PIPELINE_VERSION)
        .with("stack", single.as_deref().map_or(Json::Null, Json::from))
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
                .with("ages", ages)
                .with("scenes", disc.scenes.len() as u64)
                .with("menus", menus as u64)
                .with("menus_pruned", pruned.menus_pruned as u64)
                .with("check_states", report.states as u64)
                .with("check_bounded", bounded)
                .with("titlesets", program.titlesets.len() as u64),
        )
        .with("sizes", size_report.to_json())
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

/// The adjacency overrides of the ages `stacks` from [`ADJACENCY_OVERRIDES_DIR`], one
/// file per age, put together, and the SHA-256 of the files' contents, each after its
/// age's name and a newline, in age order; no overrides if there is no file.
fn adjacency_overrides(stacks: &[&str]) -> Result<(AdjacencyOverrides, Option<Digest>)> {
    let mut overrides = AdjacencyOverrides::default();
    let mut texts = String::new();
    for stack in stacks {
        let path = Path::new(ADJACENCY_OVERRIDES_DIR).join(format!("{stack}.json"));
        if !path.exists() {
            continue;
        }
        let text =
            fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let more = AdjacencyOverrides::from_json(&text)
            .with_context(|| format!("cannot parse {}", path.display()))?;
        overrides.scenes.extend(more.scenes);
        texts.push_str(&format!("{stack}\n{text}"));
    }
    let digest = (!texts.is_empty()).then(|| Digest::of_bytes(texts.as_bytes()));
    Ok((overrides, digest))
}

/// What each age has on the disc, for the manifest: its scenes, those play reaches
/// from first play or a checkpoint's code, and its menus.
fn ages_json(game: &Game, pruned: &Pruned) -> Json {
    let (disc, program, report) = (&pruned.disc, &pruned.program, &pruned.report);
    let reached: BTreeSet<SceneId> = report.paths.iter().map(|p| p.scene).collect();
    let mut menus: BTreeMap<SceneId, u64> = BTreeMap::new();
    for (_, m) in program.menus() {
        *menus.entry(m.scene).or_default() += 1;
    }
    let on_disc: BTreeSet<SceneId> = disc.scenes.iter().map(|s| s.id).collect();
    Json::Array(
        game.ages
            .iter()
            .map(|lowering| {
                let scenes: Vec<SceneId> = lowering
                    .disc
                    .scenes
                    .iter()
                    .map(|s| s.id)
                    .filter(|id| on_disc.contains(id))
                    .collect();
                Json::object()
                    .with("stack", lowering.report.stack.as_str())
                    .with("scenes", scenes.len() as u64)
                    .with(
                        "scenes_reached",
                        scenes.iter().filter(|s| reached.contains(s)).count() as u64,
                    )
                    .with(
                        "menus",
                        scenes
                            .iter()
                            .map(|s| menus.get(s).copied().unwrap_or(0))
                            .sum::<u64>(),
                    )
                    .with(
                        "menus_pruned",
                        lowering
                            .disc
                            .scenes
                            .iter()
                            .map(|s| {
                                let before = pruned.menus_before.get(&s.id).copied().unwrap_or(0);
                                before as u64 - menus.get(&s.id).copied().unwrap_or(0)
                            })
                            .sum::<u64>(),
                    )
            })
            .collect(),
    )
}

/// A still to make: a card's, from its age's archive, or one of the disc's own screens.
enum StillJob<'a> {
    Card { age: usize, recipe: &'a Still },
    Screen(&'a Screen),
}

/// Runs `f` on each of `items` in a pool of `jobs` threads, with a state for each
/// worker that `init` makes, and returns the results in the order of `items`. If any
/// fails, the error is the first in the order of `items`, however many threads there
/// are: the items before a failure are always tried, those after it may not be.
pub(crate) fn map_in_order<T, S, R>(
    jobs: NonZeroUsize,
    items: &[T],
    init: impl Fn() -> S + Sync + Send,
    f: impl Fn(&mut S, &T) -> Result<R> + Sync + Send,
) -> Result<Vec<R>>
where
    T: Sync,
    R: Send,
{
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(jobs.get())
        .build()
        .context("cannot start the worker threads")?;
    let first_failure = AtomicUsize::new(usize::MAX);
    let results: Vec<Option<Result<R>>> = pool.install(|| {
        items
            .par_iter()
            .enumerate()
            .map_init(init, |state, (i, item)| {
                if i > first_failure.load(Ordering::Relaxed) {
                    return None;
                }
                let result = f(state, item);
                if result.is_err() {
                    first_failure.fetch_min(i, Ordering::Relaxed);
                }
                Some(result)
            })
            .collect()
    });
    // Every item before the first failure was tried, so the first `None` can only come
    // after it, where collecting has stopped.
    results
        .into_iter()
        .map(|r| r.expect("every item before the first failure is tried"))
        .collect()
}

/// The picture of a still: its image, with the parts of its layers, then its lines,
/// drawn over it.
/// The menus of `program` that play clips or hold sounds, as the compile stage's
/// progress gives them: nothing on a disc without either.
fn clip_menus(program: &ld_compile::CompiledDisc) -> String {
    let chains = program.menus().filter(|(_, m)| m.plays_clips()).count();
    let motion = program
        .menus()
        .filter(|(_, m)| m.still.is_some() && !m.clips.is_empty())
        .count();
    let held = program.menus().filter(|(_, m)| m.sound.is_some()).count();
    match (chains + motion, held) {
        (0, 0) => String::new(),
        (_, 0) => format!(" ({chains} chains of clips, {motion} in motion)"),
        _ => format!(" ({chains} chains of clips, {motion} in motion, {held} holding sounds)"),
    }
}

/// Encodes the clips `program` plays, each with its movie's sound if it has one, and
/// the sounds its menus hold under their stills, in a pool of `jobs` threads gathered
/// in order, and records the `clips` stage: nothing on a disc without either, so that
/// its stages stay as they were.
#[allow(
    clippy::too_many_arguments,
    reason = "each is one input of the clips or one record of the build"
)]
fn make_clips(
    cache: &Cache,
    tools: &Tools,
    extracted: &ld_cache::Entry,
    game: &Game,
    program: &ld_compile::CompiledDisc,
    standard: VideoStandard,
    jobs: NonZeroUsize,
    stages: &mut Vec<StageHashes>,
    progress: &mut Progress,
) -> Result<(BTreeMap<MediaRef, ClipMedia>, BTreeMap<MediaRef, PathBuf>)> {
    let played: BTreeSet<MediaRef> = program
        .menus()
        .flat_map(|(_, m)| m.clips.iter().map(|c| c.media))
        .collect();
    let held: BTreeSet<MediaRef> = program
        .menus()
        .filter_map(|(_, m)| m.sound.map(|s| s.media))
        .collect();
    if played.is_empty() && held.is_empty() {
        return Ok((BTreeMap::new(), BTreeMap::new()));
    }
    let ffmpeg = tools.get("ffmpeg")?;
    let ffprobe = tools.get("ffprobe")?;
    // Each clip with the age whose lowering made it, and how.
    let mut list = Vec::new();
    for clip in &played {
        let (age, source) = game
            .ages
            .iter()
            .enumerate()
            .find_map(|(age, l)| l.clips.get(&clip.hash).map(|s| (age, s)))
            .with_context(|| format!("no lowering makes clip {}", clip.hash))?;
        list.push((*clip, age, source));
    }
    let files = extracted.files_dir();
    let made = map_in_order(
        jobs,
        &list,
        || MoviePictures::new(extracted, Some((&ffmpeg, &ffprobe))),
        |pictures, (clip, age, source)| {
            let lowering = &game.ages[*age];
            let look = match &source.backdrop {
                ClipBackdrop::Still(still) => {
                    let recipe = lowering
                        .stills
                        .get(still)
                        .with_context(|| format!("clip {}: no still {still}", clip.hash))?;
                    let mut archive = extract::open_archive(extracted, &lowering.report.stack)?;
                    render_still(&mut archive, recipe, pictures)?
                }
                ClipBackdrop::Image { stack, image } => {
                    let mut archive = extract::open_archive(extracted, stack)?;
                    let tag = [Tag(*b"PICT"), Tag(*b"WDIB")]
                        .into_iter()
                        .find(|&tag| archive.resources(tag).iter().any(|r| r.id() == *image))
                        .with_context(|| format!("{stack} has no image {image}"))?;
                    render_still(
                        &mut archive,
                        &Still::image(ImageRef { tag, id: *image }),
                        pictures,
                    )?
                }
                ClipBackdrop::Black => RgbImage::new(CARD_SIZE.0, CARD_SIZE.1),
            };
            // The sound: the resource the clip names, or the movie's own, or the part of it
            // that the clip plays, if it plays forwards; with the sounds mixed over it from
            // its start, if any.
            let read_sound = |sound: &ClipSound| -> Result<Vec<u8>> {
                let mut archive = extract::open_archive(extracted, &sound.stack)?;
                archive
                    .read(Tag(*b"MSND"), sound.id)
                    .with_context(|| format!("cannot read {} MSND {}", sound.stack, sound.id))
            };
            let named = source.sound.as_ref().map(read_sound).transpose()?;
            let path = source
                .movie
                .as_ref()
                .map(|movie| files.join("qtw").join(format!("{movie}.mov")));
            let base = match (&named, &path) {
                (Some(bytes), _) => Some(match source.cut {
                    Some(millis) => Sound::WaveCut {
                        bytes,
                        millis,
                        fade_millis: CUE_FADE_MILLIS,
                    },
                    None => Sound::Wave(bytes),
                }),
                (None, Some(path)) if !source.span.backwards => {
                    let info = ld_media::probe(&ffprobe, path)?;
                    let audio = info
                        .streams
                        .iter()
                        .any(|s| matches!(s.kind, ld_media::StreamKind::Audio(_)));
                    match audio {
                        false => None,
                        true if source.span == ClipSpan::WHOLE => Some(Sound::Movie(path)),
                        true => Some(Sound::MoviePart {
                            path,
                            from_millis: source.span.from_millis,
                            to_millis: source.span.to_millis,
                        }),
                    }
                }
                (None, _) => None,
            };
            let mixed: Vec<Vec<u8>> = source.mixed.iter().map(read_sound).collect::<Result<_>>()?;
            let sound =
                match base {
                    _ if !mixed.is_empty() => {
                        let added: Vec<&[u8]> = mixed.iter().map(Vec::as_slice).collect();
                        Some(encode_mixed(cache, &ffmpeg, base, &added).with_context(|| {
                            format!("cannot mix the sounds of clip {}", clip.hash)
                        })?)
                    }
                    Some(sound) => {
                        Some(encode_sound(cache, &ffmpeg, sound).with_context(|| {
                            format!("cannot encode the sound of clip {}", clip.hash)
                        })?)
                    }
                    None => None,
                };
            let encoded = match &source.movie {
                None if !source.layers.is_empty() => {
                    let paths: Vec<_> = source
                        .layers
                        .iter()
                        .map(|l| files.join("qtw").join(format!("{}.mov", l.movie)))
                        .collect();
                    let parts: Vec<Vec<LayerPart>> = source
                        .layers
                        .iter()
                        .map(|l| {
                            l.parts
                                .iter()
                                .map(|p| LayerPart {
                                    start_millis: p.start_millis,
                                    span: media_span(p.span),
                                })
                                .collect()
                        })
                        .collect();
                    let layers: Vec<MovieLayer<'_>> = source
                        .layers
                        .iter()
                        .zip(&paths)
                        .zip(&parts)
                        .map(|((l, path), parts)| MovieLayer {
                            movie: path,
                            left: l.left,
                            top: l.top,
                            parts,
                        })
                        .collect();
                    encode_layered(
                        cache,
                        &ffmpeg,
                        &ffprobe,
                        &LayeredClip {
                            look: &look,
                            layers: &layers,
                            standard,
                            quantiser: MOVIE_QUANTISER,
                        },
                    )
                    .with_context(|| format!("cannot encode clip {}", clip.hash))?
                }
                Some(movie) => {
                    let path = files.join("qtw").join(format!("{movie}.mov"));
                    let (left, top) = match source.place {
                        ClipPlace::At { left, top } => (left, top),
                        ClipPlace::Centred => {
                            let (width, height) = picture_size(&ffprobe, &path)?;
                            (
                                (i64::from(look.width()) - i64::from(width)) as i32 / 2,
                                (i64::from(look.height()) - i64::from(height)) as i32 / 2,
                            )
                        }
                    };
                    encode_clip(
                        cache,
                        &ffmpeg,
                        &ffprobe,
                        &ld_media::Clip {
                            movie: &path,
                            backdrop: Backdrop::Card {
                                look: &look,
                                left,
                                top,
                            },
                            standard,
                            quantiser: MOVIE_QUANTISER,
                            span: media_span(source.span),
                        },
                    )
                    .with_context(|| format!("cannot encode clip {} of {movie}", clip.hash))?
                }
                None => {
                    // The look held for as long as the sound plays.
                    let seconds = sound.as_ref().map_or(0.0, |s| s.seconds());
                    let rate = standard.frame_rate();
                    let frames = (seconds * rate.num as f64 / rate.den as f64).ceil() as u32;
                    encode_held(
                        cache,
                        &ffmpeg,
                        &Held {
                            picture: &look,
                            frames: frames.max(1),
                            standard,
                            quantiser: MOVIE_QUANTISER,
                        },
                    )
                    .with_context(|| format!("cannot encode clip {}", clip.hash))?
                }
            };
            Ok((encoded, sound))
        },
    )
    .context("cannot make the clips")?;
    let mut keys = Vec::new();
    let mut hashes = Vec::new();
    let mut bytes = 0;
    let mut clips = BTreeMap::new();
    for ((clip, _, _), (encoded, sound)) in list.iter().zip(made) {
        keys.push(encoded.key.to_string());
        hashes.push(file_digest(&encoded.path)?.to_string());
        bytes += encoded.bytes;
        if let Some(sound) = &sound {
            keys.push(sound.key.to_string());
            hashes.push(file_digest(&sound.path)?.to_string());
            bytes += sound.bytes;
        }
        clips.insert(
            *clip,
            ClipMedia {
                video: encoded.path,
                sound: sound.map(|s| s.path),
            },
        );
    }
    // The sounds held under stills: each a part of a sound resource played over and
    // over.
    let mut list = Vec::new();
    for sound in &held {
        let source = game
            .ages
            .iter()
            .find_map(|l| l.sounds.get(&sound.hash))
            .with_context(|| format!("no lowering makes sound {}", sound.hash))?;
        list.push((*sound, source));
    }
    let made = map_in_order(
        jobs,
        &list,
        || (),
        |(), (sound, source)| {
            let mut archive = extract::open_archive(extracted, &source.stack)?;
            let bytes = archive
                .read(Tag(*b"MSND"), source.id)
                .with_context(|| format!("cannot read {} MSND {}", source.stack, source.id))?;
            encode_sound(
                cache,
                &ffmpeg,
                Sound::WaveLooped {
                    bytes: &bytes,
                    from_millis: source.from_millis,
                    millis: source.millis,
                    fade_in_millis: source.fade_in_millis,
                    fade_millis: source.fade_millis,
                },
            )
            .with_context(|| format!("cannot encode sound {}", sound.hash))
        },
    )
    .context("cannot make the sounds held under stills")?;
    let mut sounds = BTreeMap::new();
    for ((sound, _), encoded) in list.iter().zip(made) {
        keys.push(encoded.key.to_string());
        hashes.push(file_digest(&encoded.path)?.to_string());
        bytes += encoded.bytes;
        sounds.insert(*sound, encoded.path);
    }
    // One key and one output hash for all the clips, as for the stills: in clip order,
    // each clip's sound after it, then the sounds held under stills in their order.
    stages.push(StageHashes::new(
        "clips",
        Some(Digest::of_bytes(keys.join("\n").as_bytes())),
        Some(Digest::of_bytes(hashes.join("\n").as_bytes())),
    ));
    let held = if sounds.is_empty() {
        String::new()
    } else {
        format!(", {} sounds held under stills", sounds.len())
    };
    progress.done(
        "clips",
        format!("{} clips{held}, {bytes} bytes", clips.len()),
    );
    Ok((clips, sounds))
}

fn render_still<R: Read + Seek>(
    archive: &mut Archive<R>,
    still: &Still,
    pictures: &mut MoviePictures<'_>,
) -> Result<RgbImage> {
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
    for movie in &still.movies {
        let held = pictures.get(&movie.movie, movie.millis)?;
        imageops::replace(
            &mut picture,
            held,
            i64::from(movie.left),
            i64::from(movie.top),
        );
    }
    Ok(picture)
}

/// The part of a movie a clip plays, as ld-media takes it.
fn media_span(span: ClipSpan) -> ld_media::Span {
    ld_media::Span {
        from_millis: span.from_millis,
        to_millis: span.to_millis,
        backwards: span.backwards,
    }
}

/// The pictures of movies that stills draw held, each decoded once by the worker that
/// first needs it.
struct MoviePictures<'a> {
    /// The extracted files, whose `qtw/` holds the movies.
    extracted: &'a ld_cache::Entry,
    /// ffmpeg and ffprobe, where a still draws a movie.
    tools: Option<(&'a ExternalTool, &'a ExternalTool)>,
    decoded: BTreeMap<(String, u32), RgbImage>,
}

impl<'a> MoviePictures<'a> {
    fn new(
        extracted: &'a ld_cache::Entry,
        tools: Option<(&'a ExternalTool, &'a ExternalTool)>,
    ) -> Self {
        MoviePictures {
            extracted,
            tools,
            decoded: BTreeMap::new(),
        }
    }

    /// The picture `movie` shows `millis` milliseconds after its first.
    fn get(&mut self, movie: &str, millis: u32) -> Result<&RgbImage> {
        let key = (movie.to_owned(), millis);
        if !self.decoded.contains_key(&key) {
            let (ffmpeg, ffprobe) = self
                .tools
                .context("a still draws a movie, but ffprobe was not found")?;
            let path = self
                .extracted
                .files_dir()
                .join("qtw")
                .join(format!("{movie}.mov"));
            let picture = ld_media::movie_picture(ffmpeg, ffprobe, &path, millis)
                .with_context(|| format!("cannot decode {movie} at {millis} ms"))?;
            self.decoded.insert(key.clone(), picture);
        }
        Ok(&self.decoded[&key])
    }
}

/// The picture size of the first video stream of the movie at `path`.
fn picture_size(ffprobe: &ld_cache::ExternalTool, path: &Path) -> Result<(u32, u32)> {
    let info = ld_media::probe(ffprobe, path)?;
    info.streams
        .iter()
        .find_map(|s| match &s.kind {
            ld_media::StreamKind::Video(v) => Some((v.width?, v.height?)),
            _ => None,
        })
        .with_context(|| format!("{}: no video stream of known size", path.display()))
}

/// The SHA-256 of the file at `path`.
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
    use crate::sizes::TooLarge;

    #[test]
    fn epoch_is_the_start_of_2000_and_both_image_writers_accept_it() {
        // 30 years of 365 days and 7 leap days (1972, …, 1996), in seconds.
        assert_eq!(SOURCE_DATE_EPOCH, (30 * 365 + 7) * 86_400);
        assert!((1..=ld_udf::MAX_EPOCH).contains(&SOURCE_DATE_EPOCH));
    }

    #[test]
    fn work_in_parallel_is_gathered_in_order() {
        let items: Vec<u32> = (0..200).collect();
        for jobs in [1, 2, 3, 8] {
            let jobs = NonZeroUsize::new(jobs).unwrap();
            let squares = map_in_order(jobs, &items, || (), |_, &n| Ok(n * n)).unwrap();
            assert_eq!(squares, items.iter().map(|n| n * n).collect::<Vec<_>>());
        }
    }

    #[test]
    fn the_first_failure_in_order_is_reported_whatever_the_threads() {
        let items: Vec<u32> = (0..500).collect();
        let fails = [37, 38, 120, 250, 499];
        for jobs in [1, 2, 3, 4, 8, 16] {
            let jobs = NonZeroUsize::new(jobs).unwrap();
            for _ in 0..5 {
                let error = map_in_order(
                    jobs,
                    &items,
                    || (),
                    |_, &n| {
                        // Failures come at once and the rest take a while, so with
                        // several threads a later failure often comes first in time.
                        if fails.contains(&n) {
                            bail!("item {n} fails");
                        }
                        std::thread::sleep(std::time::Duration::from_micros(200));
                        Ok(n)
                    },
                )
                .unwrap_err();
                assert_eq!(error.to_string(), "item 37 fails", "with {jobs} threads");
            }
        }
    }

    #[test]
    fn output_names_carry_stack_and_standard() {
        assert_eq!(
            output_name(Some("myst"), VideoStandard::Ntsc),
            "linking-disc-myst-ntsc"
        );
        assert_eq!(output_name(None, VideoStandard::Pal), "linking-disc-pal");
    }

    /// Builds the synthetic game disc for PAL in `dir` for `medium`.
    fn build_synthetic(dir: &Path, medium: Medium) -> Result<Built> {
        let iso = dir.join("synthetic.iso");
        if !iso.exists() {
            fs::write(&iso, ld_testkit::game::game_iso())?;
        }
        let source = crate::source::open(Some(&iso), true)?;
        let tools = Tools::new(&[], false)?;
        let options = Options {
            stack: None,
            standard: VideoStandard::Pal,
            out: dir.join("out"),
            authoring: Authoring::Native,
            imaging: Imaging::Native,
            jobs: NonZeroUsize::new(2).unwrap(),
            stills_only: false,
            medium,
        };
        build(&source, &tools, &dir.join("work"), &options)
    }

    #[test]
    fn a_disc_larger_than_its_medium_fails_and_its_bytes_are_reported() {
        let tools = Tools::new(&[], false).unwrap();
        for tool in ["ffmpeg", "ffprobe"] {
            if let Err(err) = tools.get(tool) {
                eprintln!("skipped: {err}");
                return;
            }
        }
        let dir = ld_testkit::ScratchDir::new("linking-disc-sizes");
        let built = build_synthetic(&dir, Medium::DVD5).unwrap();
        let manifest: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&built.manifest).unwrap()).unwrap();
        let image = manifest["output"]["size"].as_u64().unwrap();
        let sizes = &manifest["sizes"];
        assert_eq!(sizes["medium"]["name"], "DVD-5");
        assert_eq!(sizes["parts"]["total"], image);
        // Myst Island's stills, clips and sound, and the disc's own screens and files.
        let myst = &sizes["ages"][0];
        assert_eq!(myst["stack"], "myst");
        for part in ["stills", "clips", "sound"] {
            assert!(myst[part].as_u64().unwrap() > 0, "{part}: {sizes}");
        }
        assert_eq!(myst["other"], 0);
        assert!(sizes["disc"]["stills"].as_u64().unwrap() > 0, "{sizes}");
        assert!(sizes["disc"]["other"].as_u64().unwrap() > 0, "{sizes}");
        let total = |part: &str| -> u64 {
            sizes["ages"]
                .as_array()
                .unwrap()
                .iter()
                .chain([&sizes["disc"]])
                .map(|p| p[part].as_u64().unwrap())
                .sum()
        };
        for part in ["stills", "clips", "sound", "other", "total"] {
            assert_eq!(sizes["parts"][part], total(part), "{part}");
        }
        assert_eq!(sizes["largest_menu_vob"]["titleset"], 1);

        // A medium of the image's bytes holds it; one a byte smaller holds VIDEO_TS,
        // but not the image; one of a sector does not hold VIDEO_TS, and no image is
        // written.
        let medium = |bytes| Medium {
            name: "test medium",
            bytes,
        };
        fs::remove_dir_all(dir.join("out")).unwrap();
        build_synthetic(&dir, medium(image)).unwrap();
        let too_large = |bytes| -> TooLarge {
            let err = build_synthetic(&dir, medium(bytes)).unwrap_err();
            err.downcast_ref::<TooLarge>()
                .unwrap_or_else(|| panic!("{err:#}"))
                .clone()
        };
        let err = too_large(image - 1);
        assert_eq!((err.what, err.bytes), ("image", image));
        fs::remove_dir_all(dir.join("out")).unwrap();
        let err = too_large(2048);
        assert_eq!(err.what, "VIDEO_TS");
        assert!(err.bytes < image, "{err}");
        assert!(
            err.to_string()
                .starts_with("the disc does not fit a test medium: its VIDEO_TS is "),
            "{err}"
        );
        assert!(!dir.join("out").exists());
    }
}
