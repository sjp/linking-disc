//! `debug movie-positions`: where each movie sits on its card, found by matching the
//! movie's first and last pictures against the card's stills.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use image::{Rgb, RgbImage};
use ld_cache::ExternalTool;
use ld_media::{Located, Metric, StreamKind, decode_frames, locate, probe, score_at};
use ld_mohawk::{Action, Tag, decode_image};
use ld_myst::{MOVIE_POSITIONS, MoviePlace, Stack, movie_name};
use rayon::prelude::*;

use crate::extract;
use crate::source::Source;
use crate::tools::Tools;

/// The archives whose cards play movies.
pub(super) const STACKS: [&str; 7] = [
    "myst", "channel", "selen", "stone", "mechan", "dunny", "intro",
];

/// How many cards' matches get a picture, per movie, when every card of an archive is
/// searched.
const PICTURES_PER_SEARCH: usize = 3;

/// How many of the best matches are reported, per movie, when every card of an archive
/// is searched.
const SEARCH_ROWS: usize = 12;

/// What the data says of a movie's place on a card, to compare with what is found.
#[derive(Clone, Debug)]
pub(super) enum Given {
    /// A movie hotspot's seven words and its rectangle.
    Hotspot { words: Vec<u16>, rect: [i16; 4] },
    /// The committed table's position.
    Table { left: i16, top: i16 },
    /// Nothing: the cards are searched.
    Nothing,
}

/// One movie to place, on one or more cards of one archive.
#[derive(Clone, Debug)]
pub(super) struct Job {
    pub(super) movie: String,
    pub(super) stack: String,
    pub(super) cards: Vec<u16>,
    pub(super) given: Given,
}

/// The best match of one end of a movie on one card.
#[derive(Clone, Debug)]
struct Found {
    card: u16,
    image: u16,
    end: &'static str,
    located: Located,
}

/// Finds where movies sit on their cards and writes a report and pictures to
/// `work/debug/movie-positions/`. With no `movies`, every movie of a movie hotspot and
/// every card place of the committed table is checked; otherwise the named movies, on
/// `cards`, or on the cards the hotspots or the table give, or on every card of their
/// archive.
pub fn movie_positions(
    source: &Source,
    tools: &Tools,
    work: &Path,
    movies: &[String],
    cards: &[u16],
    metric: Metric,
) -> Result<()> {
    let extracted = extract::ensure(source, work)?;
    eprintln!("{}", extracted.describe());
    let files = extracted.entry.files_dir();
    let ffmpeg = tools.get("ffmpeg")?;
    let ffprobe = tools.get("ffprobe")?;

    let mut stacks = BTreeMap::new();
    for name in STACKS {
        let mut archive = extract::open_archive(&extracted.entry, name)?;
        let stack =
            Stack::read(name, &mut archive).with_context(|| format!("cannot read {name}.dat"))?;
        stacks.insert(name.to_owned(), (stack, archive));
    }

    let mut jobs = all_jobs(
        stacks
            .iter()
            .map(|(name, (stack, _))| (name.as_str(), stack)),
    );
    if !movies.is_empty() {
        let mut chosen = Vec::new();
        for movie in movies {
            let movie = movie_name(movie);
            let mut known: Vec<Job> = jobs.iter().filter(|j| j.movie == movie).cloned().collect();
            if known.is_empty() {
                let stack = stack_of(&movie)
                    .with_context(|| format!("the archive of {movie} is not known"))?;
                known.push(Job {
                    movie: movie.clone(),
                    stack: stack.to_owned(),
                    cards: Vec::new(),
                    given: Given::Nothing,
                });
            }
            if !cards.is_empty() {
                known.truncate(1);
            }
            for mut job in known {
                if !cards.is_empty() {
                    job.cards = cards.to_vec();
                    job.given = Given::Nothing;
                } else if job.cards.is_empty() {
                    job.cards = stacks[&job.stack].0.cards.keys().copied().collect();
                }
                chosen.push(job);
            }
        }
        jobs = chosen;
    }

    let out_dir = work.join("debug/movie-positions");
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let mut report = String::from(
        "movie\tstack\tcard\tend\timage\tleft\ttop\tscore\trunner_up\tgiven\tverdict\n",
    );
    let mut frames_of: BTreeMap<String, EndFrames> = BTreeMap::new();
    let needed: BTreeSet<&str> = jobs.iter().map(|j| j.movie.as_str()).collect();
    let decoded: Vec<(String, Result<EndFrames>)> = needed
        .par_iter()
        .map(|movie| {
            let path = files.join("qtw").join(format!("{movie}.mov"));
            (movie.to_string(), decode(&ffmpeg, &ffprobe, &path))
        })
        .collect();
    for (movie, frames) in decoded {
        match frames {
            Ok(frames) => {
                if !movies.is_empty() {
                    let stem = movie.replace(['/', ' '], "_");
                    for (end, picture) in [("first", &frames.first), ("last", &frames.last)] {
                        let file = out_dir.join(format!("{stem}-{end}.png"));
                        picture
                            .save(&file)
                            .with_context(|| format!("cannot write {}", file.display()))?;
                    }
                }
                frames_of.insert(movie, frames);
            }
            Err(e) => eprintln!("{movie}: {e:#}"),
        }
    }

    for (name, (stack, archive)) in &mut stacks {
        let stack_jobs: Vec<&Job> = jobs
            .iter()
            .filter(|j| &j.stack == name && frames_of.contains_key(&j.movie))
            .collect();
        if stack_jobs.is_empty() {
            continue;
        }
        let ids: BTreeSet<u16> = stack_jobs
            .iter()
            .flat_map(|j| &j.cards)
            .filter_map(|c| stack.cards.get(c))
            .flat_map(|c| c.images())
            .collect();
        let mut raw = Vec::new();
        for id in ids {
            if archive.resource(PICT, id).is_some() {
                raw.push((id, archive.read(PICT, id)?));
            }
        }
        let images: BTreeMap<u16, RgbImage> = raw
            .par_iter()
            .filter_map(|(id, data)| Some((*id, decode_image(data).ok()?)))
            .collect();

        let results: Vec<(&Job, Vec<Found>)> = stack_jobs
            .par_iter()
            .map(|job| {
                let frames = &frames_of[&job.movie];
                let found = job
                    .cards
                    .iter()
                    .flat_map(|&card| match_card(stack, &images, card, frames, metric))
                    .collect();
                (*job, found)
            })
            .collect();
        for (job, found) in results {
            if let Given::Table { left, top } = job.given {
                check_table(
                    &mut report,
                    &out_dir,
                    job,
                    stack,
                    &images,
                    &frames_of[&job.movie],
                    (left, top),
                    metric,
                )?;
            }
            write_job(
                &mut report,
                &out_dir,
                job,
                &found,
                &images,
                &frames_of[&job.movie],
                metric,
            )?;
        }
    }
    let path = out_dir.join("report.tsv");
    fs::write(&path, report).with_context(|| format!("cannot write {}", path.display()))?;
    println!("{} jobs; written to {}", jobs.len(), path.display());
    Ok(())
}

const PICT: Tag = Tag(*b"PICT");

/// The archive of a movie, by its folder under `qtw/`, or `None` for those at the top.
fn stack_of(movie: &str) -> Option<&'static str> {
    let (folder, _) = movie.split_once('/')?;
    Some(match folder {
        "myst" => "myst",
        "channel" | "channel2" => "channel",
        "selen" => "selen",
        "stone" => "stone",
        "mech" => "mechan",
        "dunny" => "dunny",
        "intro" => "intro",
        _ => return None,
    })
}

/// A job for each movie hotspot (per movie and card) and each card place of the table.
pub(super) fn all_jobs<'a>(stacks: impl Iterator<Item = (&'a str, &'a Stack)>) -> Vec<Job> {
    let mut jobs = Vec::new();
    for (name, stack) in stacks {
        for card in stack.cards.values() {
            for hotspot in &card.hotspots {
                let Ok(action) = &hotspot.action else {
                    continue;
                };
                let r = hotspot.record.rect;
                let rect = [r.left, r.top, r.right, r.bottom];
                for (path, words) in movies_of(action) {
                    let movie = movie_name(path);
                    if !jobs
                        .iter()
                        .any(|j: &Job| j.movie == movie && j.cards == [card.id])
                    {
                        jobs.push(Job {
                            movie,
                            stack: name.to_owned(),
                            cards: vec![card.id],
                            given: Given::Hotspot {
                                words: words.clone(),
                                rect,
                            },
                        });
                    }
                }
            }
        }
    }
    for entry in MOVIE_POSITIONS {
        if let MoviePlace::Card { card, left, top } = entry.place {
            jobs.push(Job {
                movie: entry.movie.to_owned(),
                stack: entry.stack.to_owned(),
                cards: vec![card],
                given: Given::Table { left, top },
            });
        }
    }
    jobs
}

/// The movies an action names, with their words.
fn movies_of(action: &Action) -> Vec<(&str, &Vec<u16>)> {
    match action {
        Action::Movie { path, words, .. } => vec![(path.as_str(), words)],
        Action::Switch { branches, .. } => branches.iter().flat_map(movies_of).collect(),
        _ => Vec::new(),
    }
}

/// The first and the last pictures of a movie that are not plain ([`flat`]), or its
/// first and last if all are.
#[derive(Clone, Debug)]
struct EndFrames {
    first: RgbImage,
    last: RgbImage,
}

/// Probes and decodes the ends of the movie at `path`.
fn decode(ffmpeg: &ExternalTool, ffprobe: &ExternalTool, path: &Path) -> Result<EndFrames> {
    let info = probe(ffprobe, path)?;
    let Some((width, height)) = info.streams.iter().find_map(|s| match &s.kind {
        StreamKind::Video(v) => Some((v.width?, v.height?)),
        _ => None,
    }) else {
        bail!("no video stream of known size");
    };
    let (mut first, mut last, mut first_plain, mut last_plain) = (None, None, None, None);
    decode_frames(ffmpeg, path, width, height, |picture| {
        if flat(&picture) {
            first_plain.get_or_insert_with(|| picture.clone());
            last_plain = Some(picture);
        } else {
            first.get_or_insert_with(|| picture.clone());
            last = Some(picture);
        }
    })?;
    match (first.or(first_plain), last.or(last_plain)) {
        (Some(first), Some(last)) => Ok(EndFrames { first, last }),
        _ => bail!("no picture decoded"),
    }
}

/// The best match of each end of the movie among the card's images.
fn match_card(
    stack: &Stack,
    images: &BTreeMap<u16, RgbImage>,
    card: u16,
    frames: &EndFrames,
    metric: Metric,
) -> Vec<Found> {
    let Some(card_data) = stack.cards.get(&card) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (end, picture) in [("first", &frames.first), ("last", &frames.last)] {
        if flat(picture) {
            continue;
        }
        let best = card_data
            .images()
            .into_iter()
            .filter_map(|id| Some((id, locate(images.get(&id)?, picture, metric)?)))
            .min_by(|a, b| a.1.best.score.total_cmp(&b.1.best.score));
        if let Some((image, located)) = best {
            found.push(Found {
                card,
                image,
                end,
                located,
            });
        }
    }
    found
}

/// How little a picture's pixels may differ from their mean, on average per channel,
/// for it to be too plain to place: a black or nearly black picture fits anywhere dark.
const FLAT: f64 = 2.0;

/// Whether the picture is too plain to place ([`FLAT`]).
fn flat(picture: &RgbImage) -> bool {
    let n = f64::from(picture.width()) * f64::from(picture.height());
    let mut mean = [0.0; 3];
    for p in picture.pixels() {
        for (m, c) in mean.iter_mut().zip(p.0) {
            *m += f64::from(c) / n;
        }
    }
    let spread: f64 = picture
        .pixels()
        .map(|p| {
            p.0.iter()
                .zip(mean)
                .map(|(&c, m)| (f64::from(c) - m).abs())
                .sum::<f64>()
        })
        .sum();
    spread / (n * 3.0) < FLAT
}

/// Writes a line of the report for each end of a movie of the table, with its score at
/// the table's place on the card's image where it scores best, and a picture of it
/// there.
#[allow(clippy::too_many_arguments)]
fn check_table(
    report: &mut String,
    out_dir: &Path,
    job: &Job,
    stack: &Stack,
    images: &BTreeMap<u16, RgbImage>,
    frames: &EndFrames,
    (left, top): (i16, i16),
    metric: Metric,
) -> Result<()> {
    let card = job.cards[0];
    let ids = stack
        .cards
        .get(&card)
        .map(|c| c.images())
        .unwrap_or_default();
    for (end, picture) in [("first", &frames.first), ("last", &frames.last)] {
        let best = ids
            .iter()
            .filter_map(|id| {
                let image = images.get(id)?;
                let score = score_at(image, picture, left.into(), top.into(), metric)?;
                Some((score, *id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((score, id)) = best else {
            writeln!(
                report,
                "{}\t{}\t{card}\t{end}\t-\t{left}\t{top}\t-\t-\ttable\tthe movie is not inside any of the card's images there",
                job.movie, job.stack
            )
            .expect("writing to a string");
            continue;
        };
        let file = format!(
            "{}-{card}-{end}-table.png",
            job.movie.replace(['/', ' '], "_")
        );
        let (x, y) = (u32::try_from(left)?, u32::try_from(top)?);
        overlay(&images[&id], picture, x, y)
            .save(out_dir.join(&file))
            .with_context(|| format!("cannot write {file}"))?;
        writeln!(
            report,
            "{}\t{}\t{card}\t{end}\t{id}\t{left}\t{top}\t{score:.1}\t-\ttable\tat the table's place",
            job.movie, job.stack
        )
        .expect("writing to a string");
    }
    Ok(())
}

/// Writes a job's lines of the report, and pictures of its best matches.
fn write_job(
    report: &mut String,
    out_dir: &Path,
    job: &Job,
    found: &[Found],
    images: &BTreeMap<u16, RgbImage>,
    frames: &EndFrames,
    metric: Metric,
) -> Result<()> {
    let given = match &job.given {
        Given::Hotspot { words, rect } => format!("words {words:?} rect {rect:?}"),
        Given::Table { left, top } => format!("table {left},{top}"),
        Given::Nothing => String::new(),
    };
    let mut sorted: Vec<&Found> = found.iter().collect();
    sorted.sort_by(|a, b| a.located.best.score.total_cmp(&b.located.best.score));
    let searched = matches!(job.given, Given::Nothing) && job.cards.len() > 1;
    let rows = if searched { SEARCH_ROWS } else { usize::MAX };
    let mut pictured = BTreeSet::new();
    for f in sorted.iter().take(rows) {
        let best = f.located.best;
        let picture = if f.end == "first" {
            &frames.first
        } else {
            &frames.last
        };
        let still = &images[&f.image];
        let at = |left: i64, top: i64| {
            score_at(still, picture, left, top, metric)
                .map_or("-".to_owned(), |s| format!("{s:.1}"))
        };
        let verdict = match &job.given {
            Given::Hotspot { words, .. } => {
                let (left, top) = (word(words[0]), word(words[1]));
                format!(
                    "at words {}, one lower {}",
                    at(left, top),
                    at(left, top + 1)
                )
            }
            Given::Table { left, top } => {
                format!("at table {}", at(i64::from(*left), i64::from(*top)))
            }
            Given::Nothing => String::new(),
        };
        let runner_up = f
            .located
            .runner_up
            .map_or("-".to_owned(), |r| format!("{:.1}", r.score));
        if !searched || pictured.len() < PICTURES_PER_SEARCH || pictured.contains(&f.card) {
            pictured.insert(f.card);
            let file = format!(
                "{}-{}-{}.png",
                job.movie.replace(['/', ' '], "_"),
                f.card,
                f.end
            );
            overlay(still, picture, best.left, best.top)
                .save(out_dir.join(&file))
                .with_context(|| format!("cannot write {file}"))?;
        }
        writeln!(
            report,
            "{}\t{}\t{}\t{}\t{} ({}x{})\t{}\t{}\t{:.1}\t{runner_up}\t{given}\t{verdict}",
            job.movie,
            job.stack,
            f.card,
            f.end,
            f.image,
            still.width(),
            still.height(),
            best.left,
            best.top,
            best.score
        )
        .expect("writing to a string");
    }
    if found.is_empty() {
        writeln!(
            report,
            "{}\t{}\t{:?}\t-\t-\t-\t-\t-\t-\t{given}\tno image fits, or both ends are plain",
            job.movie, job.stack, job.cards
        )
        .expect("writing to a string");
    }
    Ok(())
}

/// A coordinate word of a movie hotspot as a number: signed, less 10,000 if it is
/// 10,000 or more.
pub(super) fn word(value: u16) -> i64 {
    let value = i64::from(value as i16);
    if value >= 10_000 {
        value - 10_000
    } else {
        value
    }
}

/// The still with the picture drawn over it at `left`, `top`, outlined in red.
fn overlay(still: &RgbImage, picture: &RgbImage, left: u32, top: u32) -> RgbImage {
    let mut out = still.clone();
    image::imageops::replace(&mut out, picture, i64::from(left), i64::from(top));
    let (w, h) = picture.dimensions();
    let red = Rgb([255, 0, 0]);
    let (x0, y0) = (i64::from(left) - 1, i64::from(top) - 1);
    let (x1, y1) = (i64::from(left + w), i64::from(top + h));
    let mut put = |x: i64, y: i64| {
        if let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y))
            && x < out.width()
            && y < out.height()
        {
            out.put_pixel(x, y, red);
        }
    };
    for x in x0..=x1 {
        put(x, y0);
        put(x, y1);
    }
    for y in y0..=y1 {
        put(x0, y);
        put(x1, y);
    }
    with_close_up(&out, left, top, w, h)
}

/// The margin around the movie in the close-up, in the still's pixels.
const CLOSE_UP_MARGIN: u32 = 12;

/// `full` with a close-up of the movie's place below it, scaled up so that its edges
/// can be checked by eye.
fn with_close_up(full: &RgbImage, left: u32, top: u32, width: u32, height: u32) -> RgbImage {
    let x = left.saturating_sub(CLOSE_UP_MARGIN);
    let y = top.saturating_sub(CLOSE_UP_MARGIN);
    let w = (left + width + CLOSE_UP_MARGIN).min(full.width()) - x;
    let h = (top + height + CLOSE_UP_MARGIN).min(full.height()) - y;
    let scale = (full.width() / w).clamp(1, 4);
    let part = image::imageops::crop_imm(full, x, y, w, h).to_image();
    let close = image::imageops::resize(
        &part,
        w * scale,
        h * scale,
        image::imageops::FilterType::Nearest,
    );
    let mut out = RgbImage::new(
        full.width().max(close.width()),
        full.height() + close.height(),
    );
    image::imageops::replace(&mut out, full, 0, 0);
    image::imageops::replace(&mut out, &close, 0, i64::from(full.height()));
    out
}
