//! Clips of several movies at once, each at its own place over a card's look: a machine
//! whose parts are each a movie, played together, each a part at a time.
//!
//! A [`LayeredClip`] is made as a clip of one movie is (`clip`'s module docs), frame by
//! frame in Rust, but each frame draws every layer's picture of the moment over the
//! look, in the layers' order, before it is made a frame as a still is. Each layer plays
//! its parts ([`LayerPart`]) at their start times, each part timed alone as
//! [`span_plan`] times a span; between its parts, and after the last, a layer holds the
//! picture where its part stopped (the picture showing at the part's end, or at its
//! start for a part played backwards); before its first part it shows that part's first
//! picture. A part of no length plays nothing and only holds its picture, for a part of
//! a machine that does not move. The clip lasts until the last part has played.
//!
//! The pictures a layer shows are decoded first and held in memory: only small movies
//! are layered.
//!
//! # Cache
//!
//! Each layered clip is a run of the clip stage, keyed on the look's pixels, each
//! layer's movie, place and parts, and the settings of a clip of one movie.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use image::RgbImage;
use image::imageops;
use ld_cache::{Cache, Digest, ExternalTool, StageRun};
use ld_ir::VideoStandard;

use crate::clip::{
    FRAME_RATE_RULE, LOG_FILE, STAGE_VERSION, encoded, encoder_command, picture_size,
};
use crate::still::{CONVERSION_NAME, SCALE_FILTER_NAME, end_sequence, pixels_digest};
use crate::{
    CLIP_FILE, CLIP_STAGE, EncodedClip, Error, FrameTimes, Result, Span, Yuv420, clip_encoder_args,
    decode_frames, frame_times, picture_at, span_plan, still_frame,
};

/// Several movies played together over a card's look, each at its own place.
#[derive(Clone, Copy, Debug)]
pub struct LayeredClip<'a> {
    /// The card's look, in its own pixels, under every layer.
    pub look: &'a RgbImage,
    /// The movies, each drawn over the ones before it.
    pub layers: &'a [MovieLayer<'a>],
    /// The standard to encode for.
    pub standard: VideoStandard,
    /// The quantiser scale, 1 to 31: [`MOVIE_QUANTISER`](crate::MOVIE_QUANTISER) on the
    /// disc.
    pub quantiser: u32,
}

/// A movie at a place on the look, playing parts of itself at given times.
#[derive(Clone, Copy, Debug)]
pub struct MovieLayer<'a> {
    /// The movie file.
    pub movie: &'a Path,
    /// The movie's left edge on the look; the part off the look is not seen.
    pub left: i32,
    /// Its top edge.
    pub top: i32,
    /// Its parts, at least one, in the order they start.
    pub parts: &'a [LayerPart],
}

/// A part of a layer's movie and when it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayerPart {
    /// When it starts, in milliseconds from the clip's start.
    pub start_millis: u32,
    /// The part of the movie, and which way; one of no length (its end at its start)
    /// holds the picture at its start.
    pub span: Span,
}

impl LayerPart {
    /// Whether it plays nothing.
    fn is_held(&self) -> bool {
        self.span.to_millis == Some(self.span.from_millis)
    }
}

/// The cache run that encodes `clip`, whose layers' movie files hash to `movies`, in
/// order.
pub fn layered_run(
    clip: &LayeredClip<'_>,
    movies: &[Digest],
    ffmpeg: &ExternalTool,
    ffprobe: &ExternalTool,
) -> StageRun {
    let mut run = StageRun::new(CLIP_STAGE, STAGE_VERSION)
        .input("look", pixels_digest(clip.look))
        .setting("layers", clip.layers.len().to_string());
    for (i, (layer, &movie)) in clip.layers.iter().zip(movies).enumerate() {
        let parts: Vec<String> = layer
            .parts
            .iter()
            .map(|p| format!("{} {}", p.start_millis, p.span.setting()))
            .collect();
        run = run.input(format!("layer {i} movie"), movie).setting(
            format!("layer {i}"),
            format!("{},{}: {}", layer.left, layer.top, parts.join("; ")),
        );
    }
    run.setting("video_standard", clip.standard.name())
        .setting("scale_filter", SCALE_FILTER_NAME)
        .setting("conversion", CONVERSION_NAME)
        .setting("frame_rate_rule", FRAME_RATE_RULE)
        .setting(
            "encoder_args",
            clip_encoder_args(clip.standard, clip.quantiser).join(" "),
        )
        .external_tool(ffmpeg)
        .external_tool(ffprobe)
}

/// Encodes `clip` with `ffmpeg` and `ffprobe` (the pinned tools), or returns the clip
/// already in `cache`.
///
/// # Panics
///
/// If `clip` has no layers, a layer has no parts, or a layer's parts are not in the
/// order they start.
pub fn encode_layered(
    cache: &Cache,
    ffmpeg: &ExternalTool,
    ffprobe: &ExternalTool,
    clip: &LayeredClip<'_>,
) -> Result<EncodedClip> {
    assert!(!clip.layers.is_empty(), "a layered clip has layers");
    for layer in clip.layers {
        assert!(!layer.parts.is_empty(), "a layer has parts");
        assert!(
            layer
                .parts
                .windows(2)
                .all(|w| w[0].start_millis <= w[1].start_millis),
            "a layer's parts are in the order they start"
        );
    }
    let mut movies = Vec::with_capacity(clip.layers.len());
    for layer in clip.layers {
        let io = |source| Error::Io {
            path: layer.movie.to_owned(),
            source,
        };
        let (digest, _) = Digest::of_reader(File::open(layer.movie).map_err(io)?).map_err(io)?;
        movies.push(digest);
    }
    let run = layered_run(clip, &movies, ffmpeg, ffprobe);
    let key = run.key();
    if let Some(entry) = cache.lookup(&run)? {
        return encoded(entry.files_dir().join(CLIP_FILE), key);
    }
    let rate = clip.standard.frame_rate();
    let mut timelines = Vec::with_capacity(clip.layers.len());
    let mut pictures = Vec::with_capacity(clip.layers.len());
    for layer in clip.layers {
        let times = frame_times(ffprobe, layer.movie)?;
        let timeline = Timeline::new(&times, rate, layer.parts);
        pictures.push(decode_shown(ffmpeg, ffprobe, layer.movie, &timeline)?);
        timelines.push(timeline);
    }
    let frames = timelines.iter().map(|t| t.frames).max().unwrap_or(0).max(1);

    let pending = cache.begin(&run)?;
    let dir = pending.files_dir();
    let output = dir.join(CLIP_FILE);
    let log = dir.join(LOG_FILE);
    let path = clip.layers[0].movie;
    let log_file = File::create(&log).map_err(|source| Error::Io {
        path: log.clone(),
        source,
    })?;
    let spawn_error = |source| Error::Spawn {
        tool: ffmpeg.name().to_owned(),
        path: path.to_owned(),
        source,
    };
    let mut encoder = encoder_command(ffmpeg, clip.standard, clip.quantiser, &output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(log_file)
        .spawn()
        .map_err(spawn_error)?;
    let stdin = encoder.stdin.take().expect("stdin is piped");
    let mut sink = BufWriter::with_capacity(1 << 20, stdin);
    let mut written = Ok(());
    let mut last: Option<(Vec<usize>, Vec<u8>)> = None;
    for n in 0..frames {
        let shown: Vec<usize> = timelines.iter().map(|t| t.picture(n)).collect();
        if last.as_ref().is_none_or(|(s, _)| *s != shown) {
            let mut card = clip.look.clone();
            for ((layer, pictures), &k) in clip.layers.iter().zip(&pictures).zip(&shown) {
                imageops::replace(
                    &mut card,
                    &pictures[&k],
                    i64::from(layer.left),
                    i64::from(layer.top),
                );
            }
            let frame = still_frame(&card, clip.standard)?;
            let bytes = Yuv420::from_rgb(&frame)
                .expect("frame sizes are even")
                .to_bytes();
            last = Some((shown, bytes));
        }
        let (_, bytes) = last.as_ref().expect("a frame was made");
        if let Err(source) = sink.write_all(bytes) {
            written = Err(Error::Io {
                path: output.clone(),
                source,
            });
            break;
        }
    }
    // Closing the encoder's input ends its stream.
    if let Err(e) = sink.into_inner()
        && written.is_ok()
    {
        written = Err(Error::Io {
            path: output.clone(),
            source: e.into_error(),
        });
    }
    let status = encoder.wait().map_err(spawn_error)?;
    if !status.success() {
        return Err(Error::Failed {
            tool: ffmpeg.name().to_owned(),
            path: path.to_owned(),
            status: status.to_string(),
            stderr: fs::read_to_string(&log)
                .unwrap_or_default()
                .trim()
                .to_owned(),
        });
    }
    written?;
    end_sequence(&output)?;
    fs::remove_file(&log).map_err(|source| Error::Io {
        path: log.clone(),
        source,
    })?;
    let entry = pending.commit()?;
    encoded(entry.files_dir().join(CLIP_FILE), key)
}

/// Which picture of its movie a layer shows at each frame.
#[derive(Clone, Debug)]
struct Timeline {
    /// Each part: its first frame, the pictures it plays one frame each, and the
    /// picture it stops on.
    parts: Vec<(u32, Vec<usize>, usize)>,
    /// The frame after the last part has played.
    frames: u32,
}

impl Timeline {
    fn new(times: &FrameTimes, rate: ld_ir::Rational, parts: &[LayerPart]) -> Self {
        let last = times.timestamps.len().saturating_sub(1);
        let at = |millis: u32| picture_at(times, millis).unwrap_or(0);
        let mut out = Vec::with_capacity(parts.len());
        for part in parts {
            let span = part.span;
            let mut plays = Vec::new();
            if !part.is_held() {
                for (k, &count) in span_plan(times, rate, span).iter().enumerate() {
                    plays.extend(std::iter::repeat_n(k, count as usize));
                }
                if span.backwards {
                    plays.reverse();
                }
            }
            let stop = if span.backwards || part.is_held() {
                at(span.from_millis)
            } else {
                span.to_millis.map_or(last, at)
            };
            // The part's first frame: its start at the standard's rate, rounded to the
            // nearest, halves up.
            let num = u64::from(part.start_millis) * u64::from(rate.num);
            let den = 1000 * u64::from(rate.den);
            let first = u32::try_from((2 * num + den) / (2 * den)).expect("a clip's frame");
            out.push((first, plays, stop));
        }
        let frames = out
            .iter()
            .map(|(first, plays, _)| first + u32::try_from(plays.len()).expect("frames"))
            .max()
            .unwrap_or(0);
        Timeline { parts: out, frames }
    }

    /// The picture shown at frame `n`.
    fn picture(&self, n: u32) -> usize {
        let started = self.parts.partition_point(|(first, _, _)| *first <= n);
        let Some(index) = started.checked_sub(1) else {
            let (_, plays, stop) = &self.parts[0];
            return plays.first().copied().unwrap_or(*stop);
        };
        let (first, plays, stop) = &self.parts[index];
        plays.get((n - first) as usize).copied().unwrap_or(*stop)
    }

    /// Every picture it shows.
    fn shown(&self) -> impl Iterator<Item = usize> + '_ {
        self.parts
            .iter()
            .flat_map(|(_, plays, stop)| plays.iter().copied().chain([*stop]))
    }
}

/// Decodes the movie at `path` and keeps the pictures `timeline` shows.
fn decode_shown(
    ffmpeg: &ExternalTool,
    ffprobe: &ExternalTool,
    path: &Path,
    timeline: &Timeline,
) -> Result<BTreeMap<usize, RgbImage>> {
    let (width, height) = picture_size(ffprobe, path)?;
    let wanted: std::collections::BTreeSet<usize> = timeline.shown().collect();
    let mut kept = BTreeMap::new();
    let mut index = 0;
    decode_frames(ffmpeg, path, width, height, |picture| {
        if wanted.contains(&index) {
            kept.insert(index, picture);
        }
        index += 1;
    })?;
    match wanted.iter().find(|k| !kept.contains_key(k)) {
        Some(_) => Err(Error::FrameCount {
            path: PathBuf::from(path),
            decoded: index,
            timed: wanted.last().map_or(0, |k| k + 1),
        }),
        None => Ok(kept),
    }
}

/// The picture of the movie at `path` showing `millis` milliseconds after its first:
/// the picture a still draws for a part of a machine that a movie shows held.
pub fn movie_picture(
    ffmpeg: &ExternalTool,
    ffprobe: &ExternalTool,
    path: &Path,
    millis: u32,
) -> Result<RgbImage> {
    let times = frame_times(ffprobe, path)?;
    let (width, height) = picture_size(ffprobe, path)?;
    let wanted = picture_at(&times, millis);
    let mut found = None;
    let mut index = 0;
    decode_frames(ffmpeg, path, width, height, |picture| {
        if Some(index) == wanted {
            found = Some(picture);
        }
        index += 1;
    })?;
    found.ok_or_else(|| Error::FrameCount {
        path: path.to_owned(),
        decoded: index,
        timed: times.timestamps.len(),
    })
}
