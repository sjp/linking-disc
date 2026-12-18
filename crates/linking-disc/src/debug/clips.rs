//! `debug encode-movies`: encodes movies as clips over their cards' looks, through the
//! work cache, and reports each clip's rate, to compare with the trial encodes of
//! `docs/media.md`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::RgbImage;
use ld_cache::Cache;
use ld_ir::VideoStandard;
use ld_media::{Backdrop, Clip, encode_clip, probe};
use ld_mohawk::{Tag, decode_image};
use ld_myst::{MOVIE_POSITIONS, MoviePlace, Stack, movie_name};

use super::movies::{Given, STACKS, all_jobs, word};
use crate::extract;
use crate::pipeline::map_in_order;
use crate::source::Source;
use crate::tools::Tools;

/// The movies of the trial encodes (`docs/media.md`, Trial encodes): one or more of
/// every kind, codec, size and rate.
pub const SAMPLES: [&str; 14] = [
    "myst flyby",
    "intro/intro",
    "intro/broder",
    "myst/spage3",
    "dunny/atrus2",
    "channel/holosmsg",
    "myst/flystone",
    "myst/libelev",
    "channel/welev1up",
    "stone/keychest",
    "mech/ewindow",
    "channel/v8nwmil",
    "myst/vlt3watr",
    "selen/forwa1",
];

/// Where a movie plays, as far as encoding it needs.
enum Place {
    /// On the card `card` of `stack`, at `left`, `top`.
    Card {
        stack: String,
        card: u16,
        left: i32,
        top: i32,
    },
    FullScreen,
}

/// One clip to encode.
struct Item {
    movie: String,
    standard: VideoStandard,
    look: Option<RgbImage>,
    left: i32,
    top: i32,
}

/// Encodes `movies` (by default [`SAMPLES`]) for `standards` at `quantiser` in a pool of
/// `jobs` threads, and writes each clip's size and rate to
/// `work/debug/encode-movies/report.tsv`. The clips stay in the work cache.
pub fn encode_movies(
    source: &Source,
    tools: &Tools,
    work: &Path,
    movies: &[String],
    standards: &[VideoStandard],
    quantiser: u32,
    jobs: NonZeroUsize,
) -> Result<()> {
    if !(1..=31).contains(&quantiser) {
        bail!("the quantiser must be 1 to 31, not {quantiser}");
    }
    let extracted = extract::ensure(source, work)?;
    eprintln!("{}", extracted.describe());
    let files = extracted.entry.files_dir();
    let ffmpeg = tools.get("ffmpeg")?;
    let ffprobe = tools.get("ffprobe")?;

    let names: Vec<String> = if movies.is_empty() {
        SAMPLES.iter().map(|m| (*m).to_owned()).collect()
    } else {
        movies.iter().map(|m| movie_name(m)).collect()
    };
    let mut stacks = BTreeMap::new();
    for name in STACKS {
        let mut archive = extract::open_archive(&extracted.entry, name)?;
        let stack =
            Stack::read(name, &mut archive).with_context(|| format!("cannot read {name}.dat"))?;
        stacks.insert(name.to_owned(), (stack, archive));
    }
    let hotspots = all_jobs(
        stacks
            .iter()
            .map(|(name, (stack, _))| (name.as_str(), stack)),
    );

    let mut items = Vec::new();
    for movie in &names {
        let place = place_of(movie, &hotspots)?;
        let (look, left, top) = match place {
            Place::FullScreen => (None, 0, 0),
            Place::Card {
                stack,
                card,
                left,
                top,
            } => {
                let (cards, archive) = stacks
                    .get_mut(&stack)
                    .with_context(|| format!("no archive {stack}"))?;
                let image = cards
                    .cards
                    .get(&card)
                    .and_then(|c| c.default_image())
                    .with_context(|| format!("{stack} card {card} has no picture"))?;
                let data = archive
                    .read(Tag(*b"PICT"), image)
                    .with_context(|| format!("cannot read {stack} PICT {image}"))?;
                let look = decode_image(&data)
                    .with_context(|| format!("cannot decode {stack} PICT {image}"))?;
                (Some(look), left, top)
            }
        };
        for &standard in standards {
            items.push(Item {
                movie: movie.clone(),
                standard,
                look: look.clone(),
                left,
                top,
            });
        }
    }

    let cache = Cache::new(work);
    let results = map_in_order(
        jobs,
        &items,
        || (),
        |_, item| {
            let path = files.join("qtw").join(format!("{}.mov", item.movie));
            let backdrop = match &item.look {
                Some(look) => Backdrop::Card {
                    look,
                    left: item.left,
                    top: item.top,
                },
                None => Backdrop::FullScreen,
            };
            let clip = Clip {
                movie: &path,
                backdrop,
                standard: item.standard,
                quantiser,
                span: ld_media::Span::WHOLE,
            };
            let encoded = encode_clip(&cache, &ffmpeg, &ffprobe, &clip)
                .with_context(|| format!("cannot encode {}", item.movie))?;
            let seconds = probe(&ffprobe, &path)?
                .duration
                .with_context(|| format!("{} has no duration", item.movie))?
                .as_secs_f64();
            Ok((encoded, seconds))
        },
    )?;

    let out_dir = work.join("debug/encode-movies");
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let mut report = String::from("movie\tstandard\tquantiser\tseconds\tbytes\tmbit_s\n");
    for (item, (encoded, seconds)) in items.iter().zip(&results) {
        let rate = encoded.bytes as f64 * 8.0 / seconds / 1e6;
        let line = format!(
            "{}\t{}\t{quantiser}\t{seconds:.1}\t{}\t{rate:.2}",
            item.movie, item.standard, encoded.bytes
        );
        println!("{line}");
        writeln!(report, "{line}").expect("writing to a string");
    }
    let path = out_dir.join("report.tsv");
    fs::write(&path, report).with_context(|| format!("cannot write {}", path.display()))?;
    println!("{} clips; written to {}", items.len(), path.display());
    Ok(())
}

/// Where `movie` plays: its first place in the committed table, or its first movie
/// hotspot's.
fn place_of(movie: &str, hotspots: &[super::movies::Job]) -> Result<Place> {
    if let Some(entry) = MOVIE_POSITIONS.iter().find(|e| e.movie == movie) {
        return match entry.place {
            MoviePlace::Card { card, left, top } => Ok(Place::Card {
                stack: entry.stack.to_owned(),
                card,
                left: left.into(),
                top: top.into(),
            }),
            MoviePlace::FullScreen { .. } | MoviePlace::FlyBy => Ok(Place::FullScreen),
            MoviePlace::Unsettled { .. } => bail!("the place of {movie} is not settled"),
        };
    }
    for job in hotspots.iter().filter(|j| j.movie == movie) {
        if let Given::Hotspot { words, .. } = &job.given {
            // Word 1 is the top edge less one (`docs/formats/scripts.md`).
            return Ok(Place::Card {
                stack: job.stack.clone(),
                card: job.cards[0],
                left: i32::try_from(word(words[0]))?,
                top: i32::try_from(word(words[1]) + 1)?,
            });
        }
    }
    bail!("the place of {movie} is not known")
}
