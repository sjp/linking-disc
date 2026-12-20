//! Movies as MPEG-2 clips: a movie composited over the look of the card it plays on, at
//! the frame rate of a video standard.
//!
//! Each clip goes through the same steps:
//!
//! 1. **Time** the movie's pictures with the pinned `ffprobe`: each picture's timestamp
//!    and the last picture's duration ([`frame_times`]).
//! 2. **Plan** the frame rate: output frame *n* of the standard's rate shows the last
//!    picture whose timestamp, counted from the first picture's and rounded to the
//!    nearest output frame (halves away from zero), is *n* or less; the clip lasts until
//!    the last picture's end, rounded the same way ([`frame_plan`]). So each picture is
//!    shown a whole number of times, perhaps none: frames are only repeated or dropped,
//!    never blended. This is what ffmpeg's `fps` filter does with `round=near`, which the
//!    trial encodes used. A clip of a part of the movie ([`Span`]) plans its part
//!    alone ([`span_plan`]) and may show it backwards.
//! 3. **Decode** the pictures with the pinned `ffmpeg` ([`decode_frames`]), each as it
//!    was coded, none repeated or dropped.
//! 4. **Composite** each picture over the card's look in the look's own pixels, at the
//!    movie's place (the part off the look is not seen), and make the result a frame
//!    exactly as a still is made ([`still_frame`]): scaled into the picture rectangle of
//!    its [`FrameGeometry`] with [`SCALE_FILTER`](crate::SCALE_FILTER), black bars
//!    around it. The movie therefore lands where [`FrameGeometry::map_rect`] puts its
//!    rectangle, and the card around it is the card's still to the pixel. A
//!    full-screen movie is a frame of its own, scaled into the frame as a still is.
//! 5. **Convert** to BT.601 limited-range Y'CbCr 4:2:0 ([`Yuv420`]) and **encode** with
//!    the pinned `ffmpeg` (`mpeg2video`), with the settings of [`clip_encoder_args`]:
//!    a constant quantiser ([`MOVIE_QUANTISER`] on the disc), a GOP of 15 (PAL)
//!    or 18 (NTSC) frames with two B-frames, at most 9 Mbit/s, one thread, `bitexact`,
//!    the integer forward and simple inverse DCT in C (so the bytes are the same on
//!    every CPU architecture, as for stills), interlaced coding with the top field
//!    first, 4:3, and the standard's colour description. A `sequence_end_code` is appended, as for stills.
//!
//! Steps 2, 4 and 5's conversion are done in Rust, so they are exact and the same on
//! every machine; ffmpeg only decodes and encodes. Frames stream from the decoder
//! through Rust to the encoder, so no clip is ever held whole in memory or on disk
//! uncompressed. See `docs/decisions/0004-media-on-disc.md` for the settings.
//!
//! # Cache
//!
//! Each clip is a run of the [`STAGE`] stage, keyed on the hash of the movie file, the
//! look's pixels and the place (or full screen), the span if it is not the whole movie,
//! the standard, the quantiser, the filter, conversion and frame-rate rule names, the
//! encoder arguments and the ffmpeg and ffprobe versions. The entry holds one file, [`CLIP_FILE`].

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use image::RgbImage;
use image::imageops;
use ld_cache::{Cache, Digest, ExternalTool, StageRun};
use ld_ir::VideoStandard;
use serde::Deserialize;

use crate::still::{
    CONVERSION_NAME, SCALE_FILTER_NAME, end_sequence, file_size, file_url, pixels_digest,
};
use crate::{Error, ParseError, Rational, Result, Yuv420, decode_frames, still_frame};

/// The cache stage that encodes clips.
pub const STAGE: &str = "clip";

/// Bumped whenever the encoded bytes change for the same inputs and settings for a
/// reason the cache key does not otherwise see.
pub(crate) const STAGE_VERSION: u32 = 2;

/// The name of the encoded clip in its cache entry.
pub const CLIP_FILE: &str = "clip.m2v";

/// What the encoder printed; removed before the entry is committed.
pub(crate) const LOG_FILE: &str = "encoder.log";

/// The frame-rate rule's name in cache keys: see [`frame_plan`].
pub(crate) const FRAME_RATE_RULE: &str = "repeat-or-drop-nearest";

/// The MPEG-2 quantiser scale (`-q:v`) the disc's movies are encoded at (decision 0004).
pub const MOVIE_QUANTISER: u32 = 4;

/// The highest video bitrate a clip may declare, in bits per second (decision 0004).
pub const MOVIE_MAX_BITRATE: u32 = 9_000_000;

/// Where a clip's movie plays.
#[derive(Clone, Copy, Debug)]
pub enum Backdrop<'a> {
    /// Over the look of a card, with the movie's top left corner at `left`, `top` in the
    /// look's pixels. The part of the movie off the look is not seen.
    Card {
        /// The card's look: its picture as the player sees it when the movie plays.
        look: &'a RgbImage,
        /// The movie's left edge on the look.
        left: i32,
        /// The movie's top edge on the look.
        top: i32,
    },
    /// Full screen: the movie's pictures are scaled into the frame as stills are, with
    /// black bars around them.
    FullScreen,
}

/// A movie to encode as a clip.
#[derive(Clone, Copy, Debug)]
pub struct Clip<'a> {
    /// The movie file.
    pub movie: &'a Path,
    /// Where it plays.
    pub backdrop: Backdrop<'a>,
    /// The standard to encode for.
    pub standard: VideoStandard,
    /// The quantiser scale, 1 to 31: [`MOVIE_QUANTISER`] on the disc.
    pub quantiser: u32,
    /// Which of the movie's pictures play, and in which order.
    pub span: Span,
}

/// Which of a movie's pictures a clip plays, and in which order: a part of the movie,
/// forwards or backwards, as the game plays a part of a movie that holds two moves (a
/// bridge raised, then lowered again), or a door's movie backwards to shut it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    /// Where the part starts, in milliseconds from the movie's first picture: the
    /// picture showing then is the part's first, shown from then on.
    pub from_millis: u32,
    /// Where the part ends, in milliseconds from the movie's first picture; the movie's
    /// end if none.
    pub to_millis: Option<u32>,
    /// Whether the part plays backwards: its pictures in the reverse order, each shown
    /// as long as it is forwards.
    pub backwards: bool,
}

impl Span {
    /// The whole movie, forwards.
    pub const WHOLE: Span = Span {
        from_millis: 0,
        to_millis: None,
        backwards: false,
    };

    /// The span's setting in cache keys.
    pub(crate) fn setting(&self) -> String {
        let to = self.to_millis.map_or("end".to_owned(), |t| t.to_string());
        let way = if self.backwards {
            "backwards"
        } else {
            "forwards"
        };
        format!("{}-{to} {way}", self.from_millis)
    }
}

/// A clip encoded as an MPEG-2 elementary stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedClip {
    /// The encoded clip in its cache entry.
    pub path: PathBuf,
    /// Its size in bytes.
    pub bytes: u64,
    /// The cache key of the run that encoded it.
    pub key: Digest,
}

/// The timing of a movie's pictures, in its video stream's time base.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameTimes {
    /// The unit of the timestamps, in seconds.
    pub time_base: Rational,
    /// Each picture's timestamp, in decoding output order.
    pub timestamps: Vec<i64>,
    /// How long the last picture shows, if the movie says.
    pub last_duration: Option<i64>,
}

/// Times the pictures of the movie at `path` with `ffprobe`.
pub fn frame_times(ffprobe: &ExternalTool, path: &Path) -> Result<FrameTimes> {
    let output = ffprobe
        .command()
        .args([
            "-v",
            "error",
            "-hide_banner",
            "-threads",
            "1",
            "-of",
            "json",
        ])
        .args(["-select_streams", "v:0"])
        .args([
            "-show_entries",
            "stream=time_base:frame=best_effort_timestamp,duration",
            "-i",
        ])
        .arg(file_url(path))
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Spawn {
            tool: ffprobe.name().to_owned(),
            path: path.to_owned(),
            source,
        })?;
    if !output.status.success() {
        return Err(Error::Failed {
            tool: ffprobe.name().to_owned(),
            path: path.to_owned(),
            status: output.status.to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    parse_frame_times(&output.stdout).map_err(|source| Error::Parse {
        path: path.to_owned(),
        source,
    })
}

#[derive(Deserialize)]
struct RawTimes {
    streams: Option<Vec<RawTimeStream>>,
    frames: Option<Vec<RawFrame>>,
}

#[derive(Deserialize)]
struct RawTimeStream {
    time_base: Option<String>,
}

#[derive(Deserialize)]
struct RawFrame {
    best_effort_timestamp: Option<i64>,
    duration: Option<i64>,
}

/// Reads `ffprobe`'s JSON of a stream's time base and its frames' timestamps.
fn parse_frame_times(json: &[u8]) -> Result<FrameTimes, ParseError> {
    let raw: RawTimes = serde_json::from_slice(json)?;
    let text = raw
        .streams
        .and_then(|s| s.into_iter().next())
        .and_then(|s| s.time_base)
        .ok_or(ParseError::Missing("streams[0].time_base"))?;
    let bad = |reason| ParseError::Field {
        field: "streams[0].time_base".to_owned(),
        value: text.clone(),
        reason,
    };
    let (num, den) = text.split_once('/').ok_or_else(|| bad("not a ratio"))?;
    let time_base = Rational::new(
        num.parse().map_err(|_| bad("not a number"))?,
        den.parse().map_err(|_| bad("not a number"))?,
    )
    .ok_or_else(|| bad("zero"))?;
    let frames = raw.frames.unwrap_or_default();
    let timestamps = frames
        .iter()
        .map(|f| f.best_effort_timestamp)
        .collect::<Option<Vec<i64>>>()
        .ok_or(ParseError::Missing("frames[].best_effort_timestamp"))?;
    let last_duration = frames.last().and_then(|f| f.duration).filter(|&d| d > 0);
    Ok(FrameTimes {
        time_base,
        timestamps,
        last_duration,
    })
}

/// How many times each picture is shown at `rate` frames per second: see the module
/// docs. The counts add up to the clip's length in frames, at least one.
///
/// A picture whose timestamp is earlier than one before it is taken to start where that
/// one starts. With no duration for the last picture, it lasts as long as the one before
/// it did, or one output frame.
pub fn frame_plan(times: &FrameTimes, rate: ld_ir::Rational) -> Vec<u32> {
    let Some(&first) = times.timestamps.first() else {
        return Vec::new();
    };
    // Output frame index of a time `t` (in the time base, from the first picture):
    // t × tb × rate, rounded to the nearest, halves away from zero.
    let tb = times.time_base;
    let num = i128::from(tb.num) * i128::from(rate.num);
    let den = i128::from(tb.den) * i128::from(rate.den);
    let index = |t: i128| -> i128 {
        let t = t.max(0);
        (2 * t * num + den) / (2 * den)
    };
    let mut starts = Vec::with_capacity(times.timestamps.len());
    let mut latest = 0i128;
    for &ts in &times.timestamps {
        latest = latest.max(i128::from(ts) - i128::from(first));
        starts.push(latest);
    }
    let n = starts.len();
    let last_duration = times.last_duration.map(i128::from).unwrap_or_else(|| {
        if n >= 2 {
            starts[n - 1] - starts[n - 2]
        } else {
            0
        }
    });
    let end_time = starts[n - 1] + last_duration.max(0);
    let first_frames: Vec<i128> = starts.iter().map(|&t| index(t)).collect();
    // The clip lasts at least until the last picture has been shown once.
    let end = index(end_time).max(first_frames[n - 1] + 1);
    (0..n)
        .map(|k| {
            let from = first_frames[k];
            let to = first_frames.get(k + 1).copied().unwrap_or(end);
            u32::try_from((to - from).max(0)).expect("a clip is shorter than 2^32 frames")
        })
        .collect()
}

/// How many times each picture is shown at `rate` frames per second when only the
/// pictures of `span` play: [`frame_plan`] of the part alone, whose first picture is
/// taken to start at the part's start and whose last to end at the part's end; 0 for
/// every picture outside it. The order `span` plays the pictures in does not change
/// how often each is shown.
pub fn span_plan(times: &FrameTimes, rate: ld_ir::Rational, span: Span) -> Vec<u32> {
    let n = times.timestamps.len();
    if span.from_millis == 0 && span.to_millis.is_none() || n == 0 {
        return frame_plan(times, rate);
    }
    let (starts, end) = picture_starts(times);
    let tb = times.time_base;
    let from = in_time_base(times, span.from_millis).min(end);
    let to = span
        .to_millis
        .map_or(end, |t| in_time_base(times, t))
        .clamp(from, end);
    let next = |k: usize| starts.get(k + 1).copied().unwrap_or(end);
    let chosen: Vec<usize> = (0..n)
        .filter(|&k| starts[k] < to && next(k) > from)
        .collect();
    let mut plan = vec![0; n];
    let (Some(&head), Some(&tail)) = (chosen.first(), chosen.last()) else {
        return plan;
    };
    let part = FrameTimes {
        time_base: tb,
        timestamps: chosen
            .iter()
            .map(|&k| i64::try_from(starts[k].max(from)).expect("a time of the movie"))
            .collect(),
        last_duration: Some(
            i64::try_from(next(tail).min(to) - starts[tail].max(from)).expect("a time"),
        ),
    };
    for (k, count) in (head..=tail).zip(frame_plan(&part, rate)) {
        plan[k] = count;
    }
    plan
}

/// Each picture's start, from the first picture's, as [`frame_plan`] takes them (a
/// timestamp earlier than one before it starts where that one does), and the end of the
/// last picture, in the time base.
fn picture_starts(times: &FrameTimes) -> (Vec<i128>, i128) {
    let n = times.timestamps.len();
    let Some(&first) = times.timestamps.first() else {
        return (Vec::new(), 0);
    };
    let mut starts = Vec::with_capacity(n);
    let mut latest = 0i128;
    for &ts in &times.timestamps {
        latest = latest.max(i128::from(ts) - i128::from(first));
        starts.push(latest);
    }
    let last_duration = times.last_duration.map(i128::from).unwrap_or_else(|| {
        if n >= 2 {
            starts[n - 1] - starts[n - 2]
        } else {
            0
        }
    });
    let end = starts[n - 1] + last_duration.max(0);
    (starts, end)
}

/// A time in milliseconds from the first picture, in the time base, rounded down.
fn in_time_base(times: &FrameTimes, millis: u32) -> i128 {
    let tb = times.time_base;
    i128::from(millis) * i128::from(tb.den) / (1000 * i128::from(tb.num))
}

/// The picture showing `millis` milliseconds after the movie's first picture: the last
/// one that starts then or earlier, as [`span_plan`] counts the times; the last picture
/// at or after the movie's end. `None` for a movie of no pictures.
pub fn picture_at(times: &FrameTimes, millis: u32) -> Option<usize> {
    let (starts, _) = picture_starts(times);
    let t = in_time_base(times, millis);
    let after = starts.partition_point(|&s| s <= t);
    (!starts.is_empty()).then(|| after.saturating_sub(1))
}

/// The ffmpeg arguments that encode a clip's raw frames (after the input) for `standard`
/// at `quantiser`.
pub fn clip_encoder_args(standard: VideoStandard, quantiser: u32) -> Vec<String> {
    let (video_format, colour, gop) = match standard {
        VideoStandard::Pal => ("pal", ["bt470bg", "gamma28", "bt470bg"], "15"),
        VideoStandard::Ntsc => ("ntsc", ["smpte170m", "smpte170m", "smpte170m"], "18"),
    };
    let [primaries, transfer, matrix] = colour;
    let args = [
        ("-vf", "setfield=tff"),
        ("-c:v", "mpeg2video"),
        ("-dct", "int"),
        ("-idct", "simple"),
        ("-threads", "1"),
        ("-flags", "+bitexact+ildct"),
        ("-fflags", "+bitexact"),
        ("-g", gop),
        ("-bf", "2"),
        ("-q:v", &quantiser.to_string()),
        ("-maxrate", &MOVIE_MAX_BITRATE.to_string()),
        ("-bufsize", &crate::VBV_BUFFER_BITS.to_string()),
        ("-aspect", "4:3"),
        ("-video_format", video_format),
        ("-color_primaries", primaries),
        ("-color_trc", transfer),
        ("-colorspace", matrix),
        ("-color_range", "tv"),
        ("-f", "mpeg2video"),
    ];
    args.into_iter()
        .flat_map(|(k, v)| [k.to_owned(), v.to_owned()])
        .collect()
}

/// The cache run that encodes `clip`, whose movie file hashes to `movie`.
pub fn clip_run(
    clip: &Clip<'_>,
    movie: Digest,
    ffmpeg: &ExternalTool,
    ffprobe: &ExternalTool,
) -> StageRun {
    let mut run = StageRun::new(STAGE, STAGE_VERSION).input("movie", movie);
    run = match clip.backdrop {
        Backdrop::Card { look, left, top } => run
            .input("look", pixels_digest(look))
            .setting("place", format!("{left},{top}")),
        Backdrop::FullScreen => run.setting("place", "full-screen"),
    };
    // A whole movie forwards has no setting, so that its key is as it always was.
    if clip.span != Span::WHOLE {
        run = run.setting("span", clip.span.setting());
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

/// The frame of `standard` that shows `picture`, a picture of the movie, on `backdrop`.
pub fn clip_frame(
    picture: &RgbImage,
    backdrop: Backdrop<'_>,
    standard: VideoStandard,
) -> Result<RgbImage> {
    Ok(match backdrop {
        Backdrop::Card { look, left, top } => {
            let mut card = look.clone();
            imageops::replace(&mut card, picture, i64::from(left), i64::from(top));
            still_frame(&card, standard)?
        }
        Backdrop::FullScreen => still_frame(picture, standard)?,
    })
}

/// Encodes `clip` with `ffmpeg` and `ffprobe` (the pinned tools), or returns the clip
/// already in `cache`.
pub fn encode_clip(
    cache: &Cache,
    ffmpeg: &ExternalTool,
    ffprobe: &ExternalTool,
    clip: &Clip<'_>,
) -> Result<EncodedClip> {
    let path = clip.movie;
    let io = |source| Error::Io {
        path: path.to_owned(),
        source,
    };
    let (movie, _) = Digest::of_reader(File::open(path).map_err(io)?).map_err(io)?;
    let run = clip_run(clip, movie, ffmpeg, ffprobe);
    let key = run.key();
    if let Some(entry) = cache.lookup(&run)? {
        return encoded(entry.files_dir().join(CLIP_FILE), key);
    }
    let times = frame_times(ffprobe, path)?;
    let plan = span_plan(&times, clip.standard.frame_rate(), clip.span);
    let (width, height) = picture_size(ffprobe, path)?;

    let pending = cache.begin(&run)?;
    let dir = pending.files_dir();
    let output = dir.join(CLIP_FILE);
    let log = dir.join(LOG_FILE);
    encode_frames(ffmpeg, clip, &plan, (width, height), &output, &log)?;
    end_sequence(&output)?;
    fs::remove_file(&log).map_err(|source| Error::Io {
        path: log.clone(),
        source,
    })?;
    let entry = pending.commit()?;
    encoded(entry.files_dir().join(CLIP_FILE), key)
}

pub(crate) fn encoded(path: PathBuf, key: Digest) -> Result<EncodedClip> {
    let bytes = file_size(&path)?;
    Ok(EncodedClip { path, bytes, key })
}

/// The picture size of the movie's first video stream.
pub(crate) fn picture_size(ffprobe: &ExternalTool, path: &Path) -> Result<(u32, u32)> {
    let info = crate::probe(ffprobe, path)?;
    info.streams
        .iter()
        .find_map(|s| match &s.kind {
            crate::StreamKind::Video(v) => Some((v.width?, v.height?)),
            _ => None,
        })
        .ok_or_else(|| Error::Parse {
            path: path.to_owned(),
            source: ParseError::Missing("a video stream of known size"),
        })
}

/// Decodes the clip's movie, makes each picture a frame and writes it as many times as
/// `plan` says to an encoder writing `output`.
fn encode_frames(
    ffmpeg: &ExternalTool,
    clip: &Clip<'_>,
    plan: &[u32],
    (width, height): (u32, u32),
    output: &Path,
    log: &Path,
) -> Result<()> {
    let path = clip.movie;
    let standard = clip.standard;
    let log_file = File::create(log).map_err(|source| Error::Io {
        path: log.to_owned(),
        source,
    })?;
    let spawn_error = |source| Error::Spawn {
        tool: ffmpeg.name().to_owned(),
        path: path.to_owned(),
        source,
    };
    let mut encoder = encoder_command(ffmpeg, standard, clip.quantiser, output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(log_file)
        .spawn()
        .map_err(spawn_error)?;
    let stdin = encoder.stdin.take().expect("stdin is piped");
    let mut sink = BufWriter::with_capacity(1 << 20, stdin);
    let mut index = 0usize;
    let mut failure: Option<Error> = None;
    let mut write = |picture: &RgbImage, times: u32| -> Result<()> {
        let frame = clip_frame(picture, clip.backdrop, standard)?;
        let bytes = Yuv420::from_rgb(&frame)
            .expect("frame sizes are even")
            .to_bytes();
        for _ in 0..times {
            sink.write_all(&bytes).map_err(|source| Error::Io {
                path: output.to_owned(),
                source,
            })?;
        }
        Ok(())
    };
    // A part played backwards is held until it has all been decoded: only short parts
    // of small movies are.
    let mut held = Vec::new();
    let decoded = decode_frames(ffmpeg, path, width, height, |picture| {
        let times = plan.get(index).copied().unwrap_or(0);
        index += 1;
        if failure.is_some() || times == 0 {
            return;
        }
        if clip.span.backwards {
            held.push((picture, times));
        } else if let Err(e) = write(&picture, times) {
            failure = Some(e);
        }
    });
    for (picture, times) in held.iter().rev() {
        if failure.is_some() {
            break;
        }
        if let Err(e) = write(picture, *times) {
            failure = Some(e);
        }
    }
    drop(write);
    // Closing the encoder's input ends its stream.
    if let Err(e) = sink.into_inner() {
        failure.get_or_insert(Error::Io {
            path: output.to_owned(),
            source: e.into_error(),
        });
    }
    let status = encoder.wait().map_err(spawn_error)?;
    if !status.success() {
        return Err(Error::Failed {
            tool: ffmpeg.name().to_owned(),
            path: path.to_owned(),
            status: status.to_string(),
            stderr: fs::read_to_string(log)
                .unwrap_or_default()
                .trim()
                .to_owned(),
        });
    }
    let decoded = decoded?;
    if let Some(e) = failure {
        return Err(e);
    }
    if decoded != plan.len() {
        return Err(Error::FrameCount {
            path: path.to_owned(),
            decoded,
            timed: plan.len(),
        });
    }
    Ok(())
}

/// The encoder of raw frames of `standard`, from its standard input to `output`.
pub(crate) fn encoder_command(
    ffmpeg: &ExternalTool,
    standard: VideoStandard,
    quantiser: u32,
    output: &Path,
) -> std::process::Command {
    let frame = standard.frame_size();
    let mut command = ffmpeg.command();
    command
        .args(["-v", "error", "-hide_banner", "-nostdin", "-y"])
        .args(["-f", "rawvideo", "-pixel_format", "yuv420p"])
        .arg("-video_size")
        .arg(format!("{}x{}", frame.width, frame.height))
        .arg("-framerate")
        .arg(standard.frame_rate().to_string())
        .args(["-color_range", "tv", "-i", "pipe:0"])
        .args(clip_encoder_args(standard, quantiser))
        .arg(file_url(output));
    command
}

/// A picture held still as a clip, for a sound to play over.
#[derive(Clone, Copy, Debug)]
pub struct Held<'a> {
    /// The picture: a card's look, or a picture of the card's size; it is made a frame
    /// exactly as a still is.
    pub picture: &'a RgbImage,
    /// How many frames it lasts.
    pub frames: u32,
    /// The standard to encode for.
    pub standard: VideoStandard,
    /// The quantiser scale, 1 to 31: [`MOVIE_QUANTISER`] on the disc.
    pub quantiser: u32,
}

/// The cache run that encodes `held`.
pub fn held_run(held: &Held<'_>, ffmpeg: &ExternalTool) -> StageRun {
    StageRun::new(STAGE, STAGE_VERSION)
        .input("held", pixels_digest(held.picture))
        .setting("frames", held.frames.to_string())
        .setting("video_standard", held.standard.name())
        .setting("scale_filter", SCALE_FILTER_NAME)
        .setting("conversion", CONVERSION_NAME)
        .setting(
            "encoder_args",
            clip_encoder_args(held.standard, held.quantiser).join(" "),
        )
        .external_tool(ffmpeg)
}

/// Encodes `held` with `ffmpeg` (the pinned tool) as a clip of the [`STAGE`] stage, with
/// the settings of a movie's clip, or returns the clip already in `cache`.
pub fn encode_held(cache: &Cache, ffmpeg: &ExternalTool, held: &Held<'_>) -> Result<EncodedClip> {
    let run = held_run(held, ffmpeg);
    let key = run.key();
    if let Some(entry) = cache.lookup(&run)? {
        return encoded(entry.files_dir().join(CLIP_FILE), key);
    }
    let frame = still_frame(held.picture, held.standard)?;
    let bytes = Yuv420::from_rgb(&frame)
        .expect("frame sizes are even")
        .to_bytes();
    let pending = cache.begin(&run)?;
    let dir = pending.files_dir();
    let output = dir.join(CLIP_FILE);
    let log = dir.join(LOG_FILE);
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| Error::Io { path, source }
    };
    let log_file = File::create(&log).map_err(io(&log))?;
    let spawn_error = |source| Error::Spawn {
        tool: ffmpeg.name().to_owned(),
        path: output.clone(),
        source,
    };
    let mut encoder = encoder_command(ffmpeg, held.standard, held.quantiser, &output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(log_file)
        .spawn()
        .map_err(spawn_error)?;
    let stdin = encoder.stdin.take().expect("stdin is piped");
    let mut sink = BufWriter::with_capacity(1 << 20, stdin);
    let mut written = Ok(());
    for _ in 0..held.frames.max(1) {
        written = sink.write_all(&bytes);
        if written.is_err() {
            break;
        }
    }
    // Closing the encoder's input ends its stream.
    let closed = sink.into_inner().map(drop).map_err(|e| e.into_error());
    let status = encoder.wait().map_err(spawn_error)?;
    if !status.success() {
        return Err(Error::Failed {
            tool: ffmpeg.name().to_owned(),
            path: output.clone(),
            status: status.to_string(),
            stderr: fs::read_to_string(&log)
                .unwrap_or_default()
                .trim()
                .to_owned(),
        });
    }
    written.and(closed).map_err(io(&output))?;
    end_sequence(&output)?;
    fs::remove_file(&log).map_err(io(&log))?;
    let entry = pending.commit()?;
    encoded(entry.files_dir().join(CLIP_FILE), key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    fn times(time_base: (u64, u64), timestamps: &[i64], last: Option<i64>) -> FrameTimes {
        FrameTimes {
            time_base: Rational::new(time_base.0, time_base.1).unwrap(),
            timestamps: timestamps.to_vec(),
            last_duration: last,
        }
    }

    const PAL: ld_ir::Rational = ld_ir::Rational::new(25, 1);
    const NTSC: ld_ir::Rational = ld_ir::Rational::new(30000, 1001);

    #[test]
    fn twelve_fps_shows_each_picture_two_or_three_times() {
        // 12 pictures a second, a second long.
        let ts: Vec<i64> = (0..12).map(|i| i * 50).collect();
        let plan = frame_plan(&times((1, 600), &ts, Some(50)), PAL);
        assert_eq!(plan.iter().sum::<u32>(), 25);
        assert!(plan.iter().all(|&n| n == 2 || n == 3), "{plan:?}");
        let plan = frame_plan(&times((1, 600), &ts, Some(50)), NTSC);
        assert_eq!(plan.iter().sum::<u32>(), 30);
    }

    #[test]
    fn thirty_fps_to_pal_drops_one_picture_in_six() {
        let ts: Vec<i64> = (0..30).collect();
        let plan = frame_plan(&times((1, 30), &ts, Some(1)), PAL);
        assert_eq!(plan.iter().sum::<u32>(), 25);
        assert_eq!(plan.iter().filter(|&&n| n == 0).count(), 5);
        assert!(plan.iter().all(|&n| n <= 1));
    }

    #[test]
    fn variable_rate_follows_the_timestamps() {
        // Pictures at 0, 0.1, 0.5 and 0.52 s, the last showing 0.48 s: frames at 25 fps
        // 0, 2.5 → 3, 12.5 → 13, 13 and the end at 25.
        let plan = frame_plan(&times((1, 100), &[0, 10, 50, 52], Some(48)), PAL);
        assert_eq!(plan, vec![3, 10, 0, 12]);
    }

    #[test]
    fn start_offsets_repeated_and_backward_timestamps_are_absorbed() {
        let plan = frame_plan(&times((1, 25), &[100, 101, 101, 100, 103], None), PAL);
        // From the first: 0, 1, 1, 1 (backward, taken as 1), 3; the last lasts 2.
        assert_eq!(plan, vec![1, 0, 0, 2, 2]);
        assert_eq!(frame_plan(&times((1, 25), &[7], None), PAL), vec![1]);
        assert!(frame_plan(&times((1, 25), &[], None), PAL).is_empty());
    }

    #[test]
    fn a_span_shows_its_part_alone_from_its_start_to_its_end() {
        // 12 pictures a second for two seconds, the second second the first backwards.
        let ts: Vec<i64> = (0..24).map(|i| i * 50).collect();
        let t = times((1, 600), &ts, Some(50));
        let whole = frame_plan(&t, PAL);
        assert_eq!(span_plan(&t, PAL, Span::WHOLE), whole);
        let first = Span {
            from_millis: 0,
            to_millis: Some(1000),
            backwards: false,
        };
        let plan = span_plan(&t, PAL, first);
        assert_eq!(plan[..12], whole[..12]);
        assert!(plan[12..].iter().all(|&n| n == 0));
        let second = Span {
            from_millis: 1000,
            to_millis: None,
            backwards: true,
        };
        let plan = span_plan(&t, PAL, second);
        assert!(plan[..12].iter().all(|&n| n == 0));
        assert_eq!(plan.iter().sum::<u32>(), 25);
        // A start inside a picture shows it from there.
        let late = Span {
            from_millis: 1050,
            to_millis: Some(1500),
            backwards: false,
        };
        let plan = span_plan(&t, PAL, late);
        assert_eq!(plan[..12].iter().sum::<u32>(), 0);
        assert!(plan[12] > 0);
        assert_eq!(plan.iter().sum::<u32>(), 11, "0.45 s at 25 fps, rounded");
        assert!(plan[18..].iter().all(|&n| n == 0));
        // A span past the end plays nothing.
        let past = Span {
            from_millis: 5000,
            to_millis: None,
            backwards: false,
        };
        assert!(span_plan(&t, PAL, past).iter().all(|&n| n == 0));
    }

    #[test]
    fn ffprobe_times_are_parsed() {
        let json = br#"{"frames": [{"best_effort_timestamp": 0, "duration": 50},
            {"best_effort_timestamp": 50, "duration": 50}],
            "streams": [{"time_base": "1/600"}]}"#;
        let t = parse_frame_times(json).unwrap();
        assert_eq!(t, times((1, 600), &[0, 50], Some(50)));
        assert!(parse_frame_times(br#"{"frames": [], "streams": []}"#).is_err());
        assert!(parse_frame_times(br#"{"streams": [{"time_base": "0/1"}]}"#).is_err());
    }

    #[test]
    fn a_card_movie_is_placed_on_the_look_before_scaling() {
        let look = RgbImage::from_pixel(544, 333, Rgb([0, 0, 255]));
        let picture = RgbImage::from_pixel(10, 10, Rgb([255, 0, 0]));
        let backdrop = Backdrop::Card {
            look: &look,
            left: -5,
            top: 330,
        };
        let mut card = look.clone();
        imageops::replace(&mut card, &picture, -5, 330);
        assert_eq!(
            clip_frame(&picture, backdrop, VideoStandard::Pal).unwrap(),
            still_frame(&card, VideoStandard::Pal).unwrap()
        );
        assert_eq!(
            clip_frame(&picture, Backdrop::FullScreen, VideoStandard::Ntsc).unwrap(),
            still_frame(&picture, VideoStandard::Ntsc).unwrap()
        );
    }

    #[test]
    fn encoder_args_have_the_decided_settings() {
        let pal = clip_encoder_args(VideoStandard::Pal, 4).join(" ");
        let ntsc = clip_encoder_args(VideoStandard::Ntsc, 4).join(" ");
        assert!(pal.contains("-g 15 -bf 2 -q:v 4 -maxrate 9000000"));
        assert!(ntsc.contains("-g 18 -bf 2 -q:v 4 -maxrate 9000000"));
        assert!(pal.contains("-threads 1 -flags +bitexact+ildct -fflags +bitexact"));
        for args in [pal, ntsc] {
            assert!(args.contains("-c:v mpeg2video -dct int -idct simple -threads 1"));
        }
    }
}
