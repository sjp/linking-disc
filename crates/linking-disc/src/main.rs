//! `linking-disc` command-line interface.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use ld_ir::VideoStandard;

mod debug;
mod extract;
mod inventory;
mod pipeline;
mod sizes;
mod source;
mod tools;
mod verify;

/// The work cache, relative to the current directory. Nothing is written outside it.
const WORK_DIR: &str = "work";

/// The pipeline version: the crate version and the commit the binary was built from
/// (`0.1.0+g0123456789ab`), captured by `build.rs` from committed state only. It is
/// recorded in output manifests, never in the disc image or in a cache key.
pub const PIPELINE_VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "+", env!("LD_GIT_COMMIT"));

/// Convert a Myst Masterpiece Edition disc image into a DVD-Video ISO.
#[derive(Debug, Parser)]
#[command(name = "linking-disc", version = PIPELINE_VERSION, about)]
struct Cli {
    /// The source disc image [default: the single .iso file in source/].
    #[arg(long, global = true, value_name = "PATH")]
    source: Option<PathBuf>,

    /// Use a disc image that is not a known input, with a warning. Outputs are then
    /// marked unverified, since reproducibility is only promised for known inputs.
    #[arg(long, global = true)]
    allow_unknown_input: bool,

    /// Use NAME's binary at PATH instead of looking it up in PATH. Repeatable.
    #[arg(long = "tool", global = true, value_name = "NAME=PATH", value_parser = tools::parse_tool_arg)]
    tools: Vec<(String, PathBuf)>,

    /// Use external tools whose versions differ from the pinned ones, with a warning.
    /// The mismatch is recorded in the manifest of every stage that uses them.
    #[arg(long, global = true)]
    allow_tool_mismatch: bool,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List every file and resource in the source disc image.
    Inventory {
        /// Print the inventory as JSON instead of a summary.
        #[arg(long)]
        json: bool,
    },
    /// Extract the source disc image into the work cache.
    Extract,
    /// Build the DVD-Video ISO.
    Build {
        /// The video standard.
        #[arg(long, default_value_t = VideoStandard::Pal)]
        standard: VideoStandard,
        /// One age to build alone, for debugging (`myst`, `stone`, `mechan`, `selen`,
        /// `channel` or `dunny`) [default: the whole game].
        #[arg(long)]
        stack: Option<String>,
        /// The directory the image and its manifest are written to.
        #[arg(long, value_name = "DIR", default_value = "out")]
        out: PathBuf,
        /// How VIDEO_TS is authored: natively, or with dvdauthor to compare the two.
        #[arg(long = "backend", value_name = "BACKEND", value_enum, default_value_t)]
        authoring: pipeline::Authoring,
        /// How the image is written: natively, or with genisoimage to compare the two.
        #[arg(
            long = "image-writer",
            value_name = "WRITER",
            value_enum,
            default_value_t
        )]
        imaging: pipeline::Imaging,
        /// The number of threads to make the stills in; 1 makes them one at a time. It
        /// changes no output [default: the number of CPUs].
        #[arg(long, value_name = "N", value_parser = parse_jobs)]
        jobs: Option<NonZeroUsize>,
        /// Leave the clips out, as the dvdauthor backend always does, so that the two
        /// backends can be compared.
        #[arg(long)]
        stills_only: bool,
    },
    /// Rebuild in a fresh work cache and check every stage against the expected
    /// hashes, naming the first stage that differs.
    Verify {
        /// The video standard [default: both].
        #[arg(long)]
        standard: Option<VideoStandard>,
        /// The number of threads to make the stills in; 1 makes them one at a time. It
        /// changes no output [default: the number of CPUs].
        #[arg(long, value_name = "N", value_parser = parse_jobs)]
        jobs: Option<NonZeroUsize>,
    },
    /// Check the external tools against the pinned versions.
    Tools {
        /// The tools to check [default: all of them].
        names: Vec<String>,
    },
    /// Write decoded data to work/debug/ for checking by eye.
    #[command(hide = true, subcommand)]
    Debug(DebugCommand),
}

#[derive(Debug, Subcommand)]
enum DebugCommand {
    /// Decode every image of an archive to PNG files in work/debug/images/<stack>/.
    DumpImages {
        /// The archive, by file name without `.dat` (`myst`, `channel`, `stone`, …).
        #[arg(long)]
        stack: String,
    },
    /// Write a stack's navigation graph to work/debug/nav-graph/<stack>.json and .dot.
    NavGraph {
        /// The archive, by file name without `.dat` (`myst`, `channel`, `stone`, …).
        #[arg(long)]
        stack: String,
        /// The card to start from [default: the stack's known start card].
        #[arg(long, value_name = "CARD")]
        start: Option<u16>,
    },
    /// Lower a stack to the IR, writing the disc and the lowering report to
    /// work/debug/lower/<stack>.ir.json and <stack>.report.json.
    Lower {
        /// The archive, by file name without `.dat` (`myst`, `channel`, `stone`, …).
        #[arg(long)]
        stack: String,
        /// The card to start from [default: the stack's known start card].
        #[arg(long, value_name = "CARD")]
        start: Option<u16>,
    },
    /// Index every read and write of a game variable in an archive, writing it to
    /// work/debug/variables/<stack>.json.
    Variables {
        /// The archive, by file name without `.dat` (`myst`, `channel`, `stone`, …).
        #[arg(long)]
        stack: String,
    },
    /// Index every call of an age handler in an archive, writing it to
    /// work/debug/handlers/<stack>.json.
    Handlers {
        /// The archive, by file name without `.dat` (`myst`, `channel`, `stone`, …).
        #[arg(long)]
        stack: String,
    },
    /// Find where movies sit on their cards by matching their first and last pictures
    /// against the cards' stills, writing a report and pictures to
    /// work/debug/movie-positions/. With no --movie, checks every movie hotspot's movie
    /// and every place of the committed table.
    MoviePositions {
        /// A movie, by its path under `qtw/` without `.mov` (`myst/libelev`). Repeatable.
        #[arg(long)]
        movie: Vec<String>,
        /// A card to search [default: the cards the hotspots or the table give, or
        /// every card of the movie's archive]. Repeatable.
        #[arg(long)]
        card: Vec<u16>,
        /// Compare by correlation rather than by difference, for movies whose light
        /// differs from the still's.
        #[arg(long)]
        correlation: bool,
    },
    /// Encode movies as clips over their cards' looks, through the work cache, and
    /// report each clip's rate to work/debug/encode-movies/report.tsv. With no --movie,
    /// encodes the trial samples of docs/media.md.
    EncodeMovies {
        /// A movie, by its path under `qtw/` without `.mov` (`myst/libelev`). Repeatable.
        #[arg(long)]
        movie: Vec<String>,
        /// The video standard [default: both].
        #[arg(long)]
        standard: Option<VideoStandard>,
        /// The quantiser scale, 1 to 31.
        #[arg(long, default_value_t = ld_media::MOVIE_QUANTISER)]
        quantiser: u32,
        /// The number of clips to encode at once [default: the number of CPUs].
        #[arg(long, value_name = "N", value_parser = parse_jobs)]
        jobs: Option<NonZeroUsize>,
    },
    /// Encode sounds and movie soundtracks as AC-3, through the work cache, and report
    /// each one's rate and signal-to-noise ratio to work/debug/encode-sounds/report.tsv.
    /// With no --sound or --movie, encodes samples of every kind and codec.
    EncodeSounds {
        /// A sound resource, as `archive:name` (`myst:wind`). Repeatable.
        #[arg(long)]
        sound: Vec<String>,
        /// A movie, by its path under `qtw/` without `.mov` (`intro/broder`). Repeatable.
        #[arg(long)]
        movie: Vec<String>,
        /// The number of sounds to encode at once [default: the number of CPUs].
        #[arg(long, value_name = "N", value_parser = parse_jobs)]
        jobs: Option<NonZeroUsize>,
    },
    /// Write a trial disc of synthetic media, a still held over 20 s of a tone in VOBUs
    /// of sound only with two buttons, to work/debug/sound-trial/<standard>/ (VIDEO_TS
    /// and trial.iso), to try on players. Needs no source disc image.
    SoundTrial {
        /// The video standard [default: both].
        #[arg(long)]
        standard: Option<VideoStandard>,
    },
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Command::Inventory { .. } => "inventory",
            Command::Extract => "extract",
            Command::Build { .. } => "build",
            Command::Verify { .. } => "verify",
            Command::Tools { .. } => "tools",
            Command::Debug(_) => "debug",
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    let tools = tools::Tools::new(&cli.tools, cli.allow_tool_mismatch)?;
    if let Command::Tools { names } = &cli.command {
        return tools.check(names);
    }
    if let Command::Debug(DebugCommand::SoundTrial { standard }) = &cli.command {
        let standards = match standard {
            Some(standard) => vec![*standard],
            None => vec![VideoStandard::Pal, VideoStandard::Ntsc],
        };
        return debug::sound_trial(&tools, Path::new(WORK_DIR), &standards);
    }
    let source = source::open(cli.source.as_deref(), cli.allow_unknown_input)?;
    match cli.command {
        Command::Extract => extract::run(&source, Path::new(WORK_DIR)),
        Command::Build {
            standard,
            stack,
            out,
            authoring,
            imaging,
            jobs,
            stills_only,
        } => pipeline::run(
            &source,
            &tools,
            Path::new(WORK_DIR),
            &pipeline::Options {
                stack,
                standard,
                out,
                authoring,
                imaging,
                jobs: jobs.unwrap_or_else(default_jobs),
                stills_only,
                medium: sizes::Medium::DVD5,
            },
        ),
        Command::Verify { standard, jobs } => {
            let standards = match standard {
                Some(standard) => vec![standard],
                None => vec![VideoStandard::Pal, VideoStandard::Ntsc],
            };
            verify::run(
                &source,
                &tools,
                Path::new(WORK_DIR),
                &standards,
                jobs.unwrap_or_else(default_jobs),
            )
        }
        Command::Inventory { json } => inventory::run(&source, &tools, Path::new(WORK_DIR), json),
        Command::Debug(DebugCommand::DumpImages { stack }) => {
            debug::dump_images(&source, Path::new(WORK_DIR), &stack)
        }
        Command::Debug(DebugCommand::NavGraph { stack, start }) => {
            debug::nav_graph(&source, Path::new(WORK_DIR), &stack, start)
        }
        Command::Debug(DebugCommand::Lower { stack, start }) => {
            debug::lower(&source, Path::new(WORK_DIR), &stack, start)
        }
        Command::Debug(DebugCommand::Variables { stack }) => {
            debug::variables(&source, Path::new(WORK_DIR), &stack)
        }
        Command::Debug(DebugCommand::Handlers { stack }) => {
            debug::handlers(&source, Path::new(WORK_DIR), &stack)
        }
        Command::Debug(DebugCommand::MoviePositions {
            movie,
            card,
            correlation,
        }) => {
            let metric = if correlation {
                ld_media::Metric::Correlation
            } else {
                ld_media::Metric::Difference
            };
            debug::movie_positions(&source, &tools, Path::new(WORK_DIR), &movie, &card, metric)
        }
        Command::Debug(DebugCommand::EncodeMovies {
            movie,
            standard,
            quantiser,
            jobs,
        }) => {
            let standards = match standard {
                Some(standard) => vec![standard],
                None => vec![VideoStandard::Pal, VideoStandard::Ntsc],
            };
            debug::encode_movies(
                &source,
                &tools,
                Path::new(WORK_DIR),
                &movie,
                &standards,
                quantiser,
                jobs.unwrap_or_else(default_jobs),
            )
        }
        Command::Debug(DebugCommand::EncodeSounds { sound, movie, jobs }) => debug::encode_sounds(
            &source,
            &tools,
            Path::new(WORK_DIR),
            &sound,
            &movie,
            jobs.unwrap_or_else(default_jobs),
        ),
        other => bail!("`{}` is not implemented yet", other.name()),
    }
}

/// Parses `--jobs`: a number of threads, at least 1.
fn parse_jobs(text: &str) -> Result<NonZeroUsize, String> {
    let n: usize = text
        .parse()
        .map_err(|_| format!("{text:?} is not a number of threads"))?;
    NonZeroUsize::new(n).ok_or_else(|| "at least one thread is needed".to_owned())
}

/// The number of threads to make the stills in when `--jobs` is not given: one per
/// CPU, or 1 if their number cannot be found.
fn default_jobs() -> NonZeroUsize {
    std::thread::available_parallelism().unwrap_or(NonZeroUsize::MIN)
}

fn main() -> Result<()> {
    run(Cli::parse())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn jobs_must_be_a_positive_number() {
        assert_eq!(parse_jobs("4"), Ok(NonZeroUsize::new(4).unwrap()));
        assert!(parse_jobs("0").is_err());
        assert!(parse_jobs("-1").is_err());
        assert!(parse_jobs("all").is_err());
        assert!(Cli::try_parse_from(["linking-disc", "build", "--jobs", "0"]).is_err());
    }
}
