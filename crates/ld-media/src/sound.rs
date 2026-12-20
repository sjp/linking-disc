//! Sounds as AC-3: a sound resource or a movie's soundtrack, encoded once for both
//! standards.
//!
//! Every sound on the disc has one format (decision 0004): AC-3 at 48 kHz, mono, at
//! [`SOUND_BITRATE`] bits per second. AC-3 is the one audio format that both standards
//! allow and that is small, so a sound is encoded once and the same bytes serve PAL and
//! NTSC: the stage has no standard among its inputs.
//!
//! The pinned `ffmpeg` decodes the source (an `MSND` resource's RIFF WAVE, 16-bit mono
//! at 22,050 Hz, or a movie's first audio stream, QDesign, IMA ADPCM or 8-bit PCM),
//! mixes it down to mono and resamples it to 48 kHz with its default resampler
//! (`aresample`), and encodes it, with the arguments of [`sound_args`]: one thread,
//! `bitexact`, and ffmpeg's plain C code for every step (`-cpuflags 0`): the
//! resampler and the AC-3 encoder have code written for each CPU whose results differ
//! between x86-64 and arm64, and the C code makes the stream the same on both, for
//! about 14 % more encoding time. A stereo source (two movies have one) is mixed down rather than kept: a
//! domain of a DVD declares one format for each audio stream, so a stereo soundtrack
//! would need a stream of its own, for two of the game's 202 movies. The mix is half of
//! each channel (`rematrix_maxval=1` keeps the resampler's gains from adding up to more
//! than one), so it cannot clip and a sound in both channels keeps its level; without
//! it ffmpeg adds the channels at 0.71 each, 3 dB louder.
//!
//! The result is an AC-3 elementary stream, a run of frames of [`AC3_FRAME_SAMPLES`]
//! samples (32 ms) and [`AC3_FRAME_BYTES`] bytes each. The encoder delays the sound by
//! 256 samples and pads the last frame with silence, so the stream is up to one frame
//! and 256 samples (37 ms) longer than its source.
//!
//! # Cache
//!
//! Each sound is a run of the [`STAGE`] stage, keyed on the hash of the source's bytes,
//! the encoder arguments and the ffmpeg version. The entry holds one file,
//! [`SOUND_FILE`].

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use ld_cache::{Cache, Digest, ExternalTool, StageRun};

use crate::still::{file_size, file_url};
use crate::{Error, Result};

/// The cache stage that encodes sounds.
pub const STAGE: &str = "sound";

/// Bumped whenever the encoded bytes change for the same inputs and settings for a
/// reason the cache key does not otherwise see.
const STAGE_VERSION: u32 = 1;

/// The name of the encoded sound in its cache entry.
pub const SOUND_FILE: &str = "sound.ac3";

/// The name of a sound resource's bytes in a pending entry; removed before it is
/// committed.
const SOURCE_FILE: &str = "source.wav";

/// The sample rate of every sound on the disc, in hertz.
pub const SAMPLE_RATE: u32 = 48_000;

/// The bitrate of every sound on the disc, in bits per second (decision 0004).
pub const SOUND_BITRATE: u32 = 128_000;

/// The samples in one AC-3 frame.
pub const AC3_FRAME_SAMPLES: u32 = 1536;

/// The bytes in one AC-3 frame at [`SAMPLE_RATE`] and [`SOUND_BITRATE`]: 32 ms of
/// 128 kbit/s.
pub const AC3_FRAME_BYTES: usize = 512;

/// The AC-3 sync word that starts every frame.
pub(crate) const AC3_SYNC: [u8; 2] = [0x0b, 0x77];

/// A sound to encode.
#[derive(Clone, Copy, Debug)]
pub enum Sound<'a> {
    /// The bytes of a sound resource: a RIFF WAVE file.
    Wave(&'a [u8]),
    /// The first audio stream of the movie file at this path.
    Movie(&'a Path),
    /// A part of the first audio stream of the movie file at this path: from
    /// `from_millis` to `to_millis` (its end if `None`), in milliseconds from the
    /// movie's start, as a clip of a part of a movie plays it.
    MoviePart {
        /// The movie file.
        path: &'a Path,
        /// Where the part starts.
        from_millis: u32,
        /// Where it ends; the movie's end if none.
        to_millis: Option<u32>,
    },
    /// The first `millis` milliseconds of a sound resource (a RIFF WAVE file), fading
    /// out over the last `fade_millis` of them: a cue of a longer piece of music.
    WaveCut {
        /// The sound resource's bytes.
        bytes: &'a [u8],
        /// How much of it plays.
        millis: u32,
        /// How long the fade at its end lasts.
        fade_millis: u32,
    },
    /// A sound resource (a RIFF WAVE file) played over and over, as the game loops a
    /// card's background sound, from `from_millis` into it for `millis`, faded in over
    /// its first `fade_in_millis` and out over its last `fade_millis`.
    WaveLooped {
        /// The sound resource's bytes.
        bytes: &'a [u8],
        /// Where the part starts, counted along the loop: past the sound's end it
        /// starts again from its start.
        from_millis: u32,
        /// How long the part plays.
        millis: u32,
        /// How long the fade at its start lasts.
        fade_in_millis: u32,
        /// How long the fade at its end lasts.
        fade_millis: u32,
    },
}

/// A sound encoded as an AC-3 elementary stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedSound {
    /// The encoded sound in its cache entry.
    pub path: PathBuf,
    /// Its size in bytes.
    pub bytes: u64,
    /// How many AC-3 frames it holds, each [`AC3_FRAME_SAMPLES`] samples.
    pub frames: u64,
    /// The cache key of the run that encoded it.
    pub key: Digest,
}

impl EncodedSound {
    /// How long the stream plays, in seconds.
    pub fn seconds(&self) -> f64 {
        self.frames as f64 * f64::from(AC3_FRAME_SAMPLES) / f64::from(SAMPLE_RATE)
    }
}

/// The ffmpeg arguments that encode a sound, after its input and before the output.
pub fn sound_args() -> Vec<String> {
    part_args(None)
}

/// Milliseconds as ffmpeg's seconds.
fn seconds(millis: u32) -> String {
    format!("{}.{:03}", millis / 1000, millis % 1000)
}

/// The part of a sound to encode: from `from` to `to` milliseconds (its end if
/// `None`), faded in over its first `fade_in` and out over its last `fade_out` if it has
/// an end, of the sound played over and over if `looped`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part {
    from: u32,
    to: Option<u32>,
    fade_in: u32,
    fade_out: u32,
    looped: bool,
}

impl Part {
    /// The part from `from` to `to`, faded out over its last `fade_out`.
    fn cut(from: u32, to: Option<u32>, fade_out: u32) -> Part {
        Part {
            from,
            to,
            fade_in: 0,
            fade_out,
            looped: false,
        }
    }
}

/// The ffmpeg filters that loop a sound if asked, cut the part and start it at time
/// zero, then fade it in and out as asked.
fn part_filters(part: Part) -> String {
    let Part {
        from,
        to,
        fade_in,
        fade_out,
        looped,
    } = part;
    let end = to.map_or(String::new(), |to| format!(":end={}", seconds(to)));
    // Looped without end: `size` is the most samples the filter holds, more than any
    // sound resource has.
    let mut filters = if looped {
        "aloop=loop=-1:size=2147483647,".to_owned()
    } else {
        String::new()
    };
    filters += &format!("atrim=start={}{end},asetpts=PTS-STARTPTS", seconds(from));
    let length = to.map(|to| to.saturating_sub(from));
    if fade_in > 0 {
        let fade = length.map_or(fade_in, |l| fade_in.min(l));
        filters += &format!(",afade=t=in:st=0:d={}", seconds(fade));
    }
    if let Some(length) = length
        && fade_out > 0
    {
        let fade = fade_out.min(length);
        filters += &format!(
            ",afade=t=out:st={}:d={}",
            seconds(length - fade),
            seconds(fade)
        );
    }
    filters
}

/// The part of `sound` to cut, if any.
fn cut_of(sound: Sound<'_>) -> Option<Part> {
    match sound {
        Sound::MoviePart {
            from_millis,
            to_millis,
            ..
        } => Some(Part::cut(from_millis, to_millis, 0)),
        Sound::WaveCut {
            millis,
            fade_millis,
            ..
        } => Some(Part::cut(0, Some(millis), fade_millis)),
        Sound::WaveLooped {
            from_millis,
            millis,
            fade_in_millis,
            fade_millis,
            ..
        } => Some(Part {
            from: from_millis,
            to: Some(from_millis.saturating_add(millis)),
            fade_in: fade_in_millis,
            fade_out: fade_millis,
            looped: true,
        }),
        Sound::Wave(_) | Sound::Movie(_) => None,
    }
}

/// The ffmpeg arguments that encode a part of a sound, or the whole sound: the part is
/// cut from the decoded samples and starts at time zero, before it is resampled.
fn part_args(part: Option<Part>) -> Vec<String> {
    let bitrate = SOUND_BITRATE.to_string();
    let mut resample = format!("aresample=osr={SAMPLE_RATE}:ochl=mono:rematrix_maxval=1");
    if let Some(part) = part {
        resample = format!("{},{resample}", part_filters(part));
    }
    [
        "-cpuflags",
        "0",
        "-map",
        "0:a:0",
        "-af",
        &resample,
        "-c:a",
        "ac3",
        "-b:a",
        &bitrate,
        "-threads",
        "1",
        "-flags",
        "+bitexact",
        "-fflags",
        "+bitexact",
        "-f",
        "ac3",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// The cache run that encodes a sound whose source bytes hash to `source`.
pub fn sound_run(source: Digest, ffmpeg: &ExternalTool) -> StageRun {
    args_run(source, &sound_args(), ffmpeg)
}

fn args_run(source: Digest, args: &[String], ffmpeg: &ExternalTool) -> StageRun {
    StageRun::new(STAGE, STAGE_VERSION)
        .input("source", source)
        .setting("args", args.join(" "))
        .external_tool(ffmpeg)
}

/// Encodes `sound` with `ffmpeg` (the pinned tool), or returns the stream already in
/// `cache`.
pub fn encode_sound(
    cache: &Cache,
    ffmpeg: &ExternalTool,
    sound: Sound<'_>,
) -> Result<EncodedSound> {
    let args = part_args(cut_of(sound));
    let source = match sound {
        Sound::Wave(bytes) | Sound::WaveCut { bytes, .. } | Sound::WaveLooped { bytes, .. } => {
            Digest::of_bytes(bytes)
        }
        Sound::Movie(path) | Sound::MoviePart { path, .. } => {
            let io = |source| Error::Io {
                path: path.to_owned(),
                source,
            };
            Digest::of_reader(File::open(path).map_err(io)?)
                .map_err(io)?
                .0
        }
    };
    let run = args_run(source, &args, ffmpeg);
    let key = run.key();
    if let Some(entry) = cache.lookup(&run)? {
        return encoded(entry.files_dir().join(SOUND_FILE), key);
    }
    let pending = cache.begin(&run)?;
    let dir = pending.files_dir();
    let output = dir.join(SOUND_FILE);
    let (input, written) = match sound {
        Sound::Wave(bytes) | Sound::WaveCut { bytes, .. } | Sound::WaveLooped { bytes, .. } => {
            let path = dir.join(SOURCE_FILE);
            fs::write(&path, bytes).map_err(|source| Error::Io {
                path: path.clone(),
                source,
            })?;
            (path.clone(), Some(path))
        }
        Sound::Movie(path) | Sound::MoviePart { path, .. } => (path.to_owned(), None),
    };
    let result = ffmpeg
        .command()
        .args(["-v", "error", "-hide_banner", "-nostdin", "-y"])
        .args(["-threads", "1", "-i"])
        .arg(file_url(&input))
        .args(&args)
        .arg(file_url(&output))
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Spawn {
            tool: ffmpeg.name().to_owned(),
            path: input.clone(),
            source,
        })?;
    if !result.status.success() {
        return Err(Error::Failed {
            tool: ffmpeg.name().to_owned(),
            path: input,
            status: result.status.to_string(),
            stderr: String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        });
    }
    if let Some(path) = written {
        fs::remove_file(&path).map_err(|source| Error::Io { path, source })?;
    }
    check_frames(&output)?;
    let entry = pending.commit()?;
    encoded(entry.files_dir().join(SOUND_FILE), key)
}

/// The ffmpeg arguments that mix `inputs` sounds, each decoded, mixed down to mono and
/// resampled as [`sound_args`] does (the first cut to `part` first, if given), added
/// together from their starts at full level, and encoded as one, for as long as the
/// longest plays.
fn mix_args(inputs: usize, part: Option<Part>) -> Vec<String> {
    let resample = format!("aresample=osr={SAMPLE_RATE}:ochl=mono:rematrix_maxval=1");
    let mut graph = String::new();
    for i in 0..inputs {
        let mut chain = resample.clone();
        if i == 0
            && let Some(part) = part
        {
            chain = format!("{},{chain}", part_filters(part));
        }
        graph += &format!("[{i}:a:0]{chain}[a{i}];");
    }
    for i in 0..inputs {
        graph += &format!("[a{i}]");
    }
    graph += &format!("amix=inputs={inputs}:duration=longest:normalize=0[mix]");
    let bitrate = SOUND_BITRATE.to_string();
    [
        "-cpuflags",
        "0",
        "-filter_complex",
        &graph,
        "-map",
        "[mix]",
        "-c:a",
        "ac3",
        "-b:a",
        &bitrate,
        "-threads",
        "1",
        "-flags",
        "+bitexact",
        "-fflags",
        "+bitexact",
        "-f",
        "ac3",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// Encodes `base` with the sound resources `added` (RIFF WAVE files) played over it from
/// its start, as one sound, with `ffmpeg` (the pinned tool), or returns the stream
/// already in `cache`: a movie's soundtrack with the sounds of the click that starts
/// it. With no `base`, the added sounds alone, together. The mix adds the sounds at
/// their own levels; it lasts as long as the longest of them.
pub fn encode_mixed(
    cache: &Cache,
    ffmpeg: &ExternalTool,
    base: Option<Sound<'_>>,
    added: &[&[u8]],
) -> Result<EncodedSound> {
    let part = base.and_then(cut_of);
    let inputs = usize::from(base.is_some()) + added.len();
    let args = mix_args(inputs, part);
    let mut sources = Vec::new();
    match base {
        Some(
            Sound::Wave(bytes) | Sound::WaveCut { bytes, .. } | Sound::WaveLooped { bytes, .. },
        ) => {
            sources.push(Digest::of_bytes(bytes));
        }
        Some(Sound::Movie(path) | Sound::MoviePart { path, .. }) => {
            let io = |source| Error::Io {
                path: path.to_owned(),
                source,
            };
            sources.push(
                Digest::of_reader(File::open(path).map_err(io)?)
                    .map_err(io)?
                    .0,
            );
        }
        None => {}
    }
    sources.extend(added.iter().map(|bytes| Digest::of_bytes(bytes)));
    let listed: Vec<String> = sources.iter().map(ToString::to_string).collect();
    let run = args_run(
        Digest::of_bytes(listed.join("\n").as_bytes()),
        &args,
        ffmpeg,
    );
    let key = run.key();
    if let Some(entry) = cache.lookup(&run)? {
        return encoded(entry.files_dir().join(SOUND_FILE), key);
    }
    let pending = cache.begin(&run)?;
    let dir = pending.files_dir();
    let output = dir.join(SOUND_FILE);
    let mut paths = Vec::new();
    let mut written = Vec::new();
    let mut write = |name: String, bytes: &[u8]| -> Result<PathBuf> {
        let path = dir.join(name);
        fs::write(&path, bytes).map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?;
        written.push(path.clone());
        Ok(path)
    };
    match base {
        Some(
            Sound::Wave(bytes) | Sound::WaveCut { bytes, .. } | Sound::WaveLooped { bytes, .. },
        ) => {
            paths.push(write("base.wav".to_owned(), bytes)?);
        }
        Some(Sound::Movie(path) | Sound::MoviePart { path, .. }) => paths.push(path.to_owned()),
        None => {}
    }
    for (i, bytes) in added.iter().enumerate() {
        paths.push(write(format!("added-{i}.wav"), bytes)?);
    }
    let mut command = ffmpeg.command();
    command
        .args(["-v", "error", "-hide_banner", "-nostdin", "-y"])
        .args(["-threads", "1"]);
    for path in &paths {
        command.arg("-i").arg(file_url(path));
    }
    let result = command
        .args(&args)
        .arg(file_url(&output))
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Spawn {
            tool: ffmpeg.name().to_owned(),
            path: paths[0].clone(),
            source,
        })?;
    if !result.status.success() {
        return Err(Error::Failed {
            tool: ffmpeg.name().to_owned(),
            path: paths[0].clone(),
            status: result.status.to_string(),
            stderr: String::from_utf8_lossy(&result.stderr).trim().to_owned(),
        });
    }
    for path in written {
        fs::remove_file(&path).map_err(|source| Error::Io { path, source })?;
    }
    check_frames(&output)?;
    let entry = pending.commit()?;
    encoded(entry.files_dir().join(SOUND_FILE), key)
}

fn encoded(path: PathBuf, key: Digest) -> Result<EncodedSound> {
    let bytes = file_size(&path)?;
    Ok(EncodedSound {
        path,
        bytes,
        frames: bytes / AC3_FRAME_BYTES as u64,
        key,
    })
}

/// Checks that the stream at `path` is whole AC-3 frames of [`AC3_FRAME_BYTES`], at
/// least one.
fn check_frames(path: &Path) -> Result<()> {
    let stream = fs::read(path).map_err(|source| Error::Io {
        path: path.to_owned(),
        source,
    })?;
    let whole = !stream.is_empty()
        && stream.len() % AC3_FRAME_BYTES == 0
        && stream
            .chunks(AC3_FRAME_BYTES)
            .all(|frame| frame.starts_with(&AC3_SYNC));
    if whole {
        Ok(())
    } else {
        Err(Error::NotAc3Frames {
            path: path.to_owned(),
            bytes: stream.len(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_have_the_decided_format() {
        let args = sound_args().join(" ");
        assert!(
            args.contains(
                "-af aresample=osr=48000:ochl=mono:rematrix_maxval=1 -c:a ac3 -b:a 128000"
            ),
            "{args}"
        );
        assert!(args.contains("-threads 1 -flags +bitexact -fflags +bitexact"));
        // ffmpeg's plain C code, the same on every CPU, resamples and encodes.
        assert!(args.starts_with("-cpuflags 0 "), "{args}");
        assert!(mix_args(2, None).join(" ").starts_with("-cpuflags 0 "));
        // A part is cut before it is resampled, and starts at time zero.
        let part = part_args(Some(Part::cut(1500, Some(12_050), 0))).join(" ");
        assert!(
            part.contains(
                "-af atrim=start=1.500:end=12.050,asetpts=PTS-STARTPTS,aresample=osr=48000"
            ),
            "{part}"
        );
        let rest = part_args(Some(Part::cut(61_007, None, 0))).join(" ");
        assert!(rest.contains("-af atrim=start=61.007,asetpts"), "{rest}");
        // A cue fades out over the end of its part.
        let cue = part_args(Some(Part::cut(0, Some(10_000), 2000))).join(" ");
        assert!(
            cue.contains(
                "-af atrim=start=0.000:end=10.000,asetpts=PTS-STARTPTS,afade=t=out:st=8.000:d=2.000,aresample"
            ),
            "{cue}"
        );
        // A looped part is cut from the sound played over and over, faded in and out.
        let looped = part_args(Some(Part {
            from: 10_000,
            to: Some(20_000),
            fade_in: 500,
            fade_out: 2000,
            looped: true,
        }))
        .join(" ");
        assert!(
            looped.contains(
                "-af aloop=loop=-1:size=2147483647,atrim=start=10.000:end=20.000,\
                 asetpts=PTS-STARTPTS,afade=t=in:st=0:d=0.500,afade=t=out:st=8.000:d=2.000,\
                 aresample"
            ),
            "{looped}"
        );
        // 1536 samples at 48 kHz are 32 ms; 32 ms of 128 kbit/s are 512 bytes.
        assert_eq!(
            u64::from(SOUND_BITRATE) * u64::from(AC3_FRAME_SAMPLES) / u64::from(SAMPLE_RATE) / 8,
            AC3_FRAME_BYTES as u64
        );
    }
}
