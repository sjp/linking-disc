//! Describing a movie with `ffprobe`.

use std::ffi::OsString;
use std::fmt;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use ld_cache::ExternalTool;
use serde::Deserialize;

use crate::{Error, ParseError, Result};

/// A positive rational number, such as a frame rate or a time base, as `ffprobe` gives
/// it (not reduced).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rational {
    /// The numerator, never zero.
    pub num: u64,
    /// The denominator, never zero.
    pub den: u64,
}

impl Rational {
    /// `num/den`, or `None` if either is zero.
    pub fn new(num: u64, den: u64) -> Option<Rational> {
        (num != 0 && den != 0).then_some(Rational { num, den })
    }
}

impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.num, self.den)
    }
}

/// What `ffprobe` reports about a movie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovieInfo {
    /// The demuxer's format names, e.g. `mov,mp4,m4a,3gp,3g2,mj2` for QuickTime.
    pub container: String,
    /// The length of the whole movie, if known.
    pub duration: Option<Duration>,
    /// The streams, in file order.
    pub streams: Vec<StreamInfo>,
}

/// One stream (track) of a movie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StreamInfo {
    /// The stream's index in the movie.
    pub index: u32,
    /// The codec, e.g. `cinepak` or `qdm2`, if ffmpeg knows it.
    pub codec: Option<String>,
    /// The four-character code stored in the file, e.g. `cvid`.
    pub codec_tag: Option<String>,
    /// The unit of the stream's timestamps, in seconds.
    pub time_base: Option<Rational>,
    /// The length of the stream, if known.
    pub duration: Option<Duration>,
    /// The number of frames the container declares, if it does. For audio this is the
    /// container's count of samples or packets, depending on the format.
    pub frame_count: Option<u64>,
    /// What kind of stream it is, with the details of that kind.
    pub kind: StreamKind,
}

/// The kind of a stream and its kind-specific details.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StreamKind {
    /// Pictures.
    Video(VideoInfo),
    /// Sound.
    Audio(AudioInfo),
    /// Anything else (data, subtitles, ...), with the type `ffprobe` gives, or `unknown`.
    Other(String),
}

/// Details of a video stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoInfo {
    /// Width in pixels, if known.
    pub width: Option<u32>,
    /// Height in pixels, if known.
    pub height: Option<u32>,
    /// The decoded pixel format, e.g. `rgb24` or `yuv410p`, if known.
    pub pixel_format: Option<String>,
    /// The frame rate.
    pub frame_rate: FrameRate,
}

/// The frame rate of a video stream, from `ffprobe`'s base rate (`r_frame_rate`, the
/// lowest rate that represents every timestamp) and average rate (`avg_frame_rate`,
/// frames divided by duration).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameRate {
    /// The base and average rates are the same.
    Constant(Rational),
    /// The average rate differs from the base rate: frame durations differ. This
    /// includes movies in which only the last frame is shorter or longer.
    Variable {
        /// The base rate.
        base: Rational,
        /// The average rate.
        average: Rational,
    },
    /// At least one of the two rates is missing, so it is not known whether the rate is
    /// constant.
    Unknown {
        /// The base rate, if given.
        base: Option<Rational>,
        /// The average rate, if given.
        average: Option<Rational>,
    },
}

/// Details of an audio stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioInfo {
    /// Samples per second, if known.
    pub sample_rate: Option<u32>,
    /// Number of channels, if known.
    pub channels: Option<u32>,
    /// The decoded sample format, e.g. `s16` or `u8`, if known.
    pub sample_format: Option<String>,
}

/// Describes the movie at `path` by running `ffprobe`, which must be the pinned
/// `ffprobe` tool.
pub fn probe(ffprobe: &ExternalTool, path: &Path) -> Result<MovieInfo> {
    // The `file:` protocol stops a path that looks like a URL or an option from being
    // read as one.
    let mut input = OsString::from("file:");
    input.push(path.as_os_str());
    let output = ffprobe
        .command()
        .args(["-v", "error", "-hide_banner", "-of", "json"])
        .args(["-show_streams", "-show_format", "-i"])
        .arg(input)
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
    parse_ffprobe(&output.stdout).map_err(|source| Error::Parse {
        path: path.to_owned(),
        source,
    })
}

/// Reads the output of `ffprobe -of json -show_streams -show_format`.
pub fn parse_ffprobe(json: &[u8]) -> Result<MovieInfo, ParseError> {
    let raw: RawOutput = serde_json::from_slice(json)?;
    let format = raw.format.ok_or(ParseError::Missing("format"))?;
    let container = format
        .format_name
        .ok_or(ParseError::Missing("format.format_name"))?;
    let duration = parse_duration("format.duration", format.duration.as_deref())?;
    let streams = raw
        .streams
        .unwrap_or_default()
        .into_iter()
        .enumerate()
        .map(|(i, stream)| stream.into_info(i))
        .collect::<Result<_, _>>()?;
    Ok(MovieInfo {
        container,
        duration,
        streams,
    })
}

#[derive(Deserialize)]
struct RawOutput {
    streams: Option<Vec<RawStream>>,
    format: Option<RawFormat>,
}

#[derive(Deserialize)]
struct RawFormat {
    format_name: Option<String>,
    duration: Option<String>,
}

#[derive(Deserialize)]
struct RawStream {
    index: u32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    codec_tag_string: Option<String>,
    time_base: Option<String>,
    duration: Option<String>,
    nb_frames: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    pix_fmt: Option<String>,
    r_frame_rate: Option<String>,
    avg_frame_rate: Option<String>,
    sample_rate: Option<String>,
    channels: Option<u32>,
    sample_fmt: Option<String>,
}

impl RawStream {
    fn into_info(self, position: usize) -> Result<StreamInfo, ParseError> {
        let field = |name: &str| format!("streams[{position}].{name}");
        let kind = match self.codec_type.as_deref() {
            Some("video") => {
                let base = parse_rational(&field("r_frame_rate"), self.r_frame_rate.as_deref())?;
                let average =
                    parse_rational(&field("avg_frame_rate"), self.avg_frame_rate.as_deref())?;
                let frame_rate = match (base, average) {
                    (Some(base), Some(average)) if base == average => FrameRate::Constant(base),
                    (Some(base), Some(average)) => FrameRate::Variable { base, average },
                    (base, average) => FrameRate::Unknown { base, average },
                };
                StreamKind::Video(VideoInfo {
                    width: self.width.filter(|&w| w != 0),
                    height: self.height.filter(|&h| h != 0),
                    pixel_format: self.pix_fmt,
                    frame_rate,
                })
            }
            Some("audio") => StreamKind::Audio(AudioInfo {
                sample_rate: parse_int(&field("sample_rate"), self.sample_rate.as_deref())?
                    .filter(|&r| r != 0),
                channels: self.channels.filter(|&c| c != 0),
                sample_format: self.sample_fmt,
            }),
            other => StreamKind::Other(other.unwrap_or("unknown").to_owned()),
        };
        Ok(StreamInfo {
            index: self.index,
            codec: self.codec_name,
            codec_tag: self.codec_tag_string,
            time_base: parse_rational(&field("time_base"), self.time_base.as_deref())?,
            duration: parse_duration(&field("duration"), self.duration.as_deref())?,
            frame_count: parse_int(&field("nb_frames"), self.nb_frames.as_deref())?,
            kind,
        })
    }
}

fn bad(field: &str, value: &str, reason: &'static str) -> ParseError {
    ParseError::Field {
        field: field.to_owned(),
        value: value.to_owned(),
        reason,
    }
}

/// `num/den`; `None` if absent or if either part is zero (`0/0` is how `ffprobe` says
/// "unknown").
fn parse_rational(field: &str, value: Option<&str>) -> Result<Option<Rational>, ParseError> {
    let Some(value) = value else { return Ok(None) };
    let (num, den) = value
        .split_once('/')
        .ok_or_else(|| bad(field, value, "expected num/den"))?;
    let parse = |part: &str| {
        part.parse::<u64>()
            .map_err(|_| bad(field, value, "expected num/den with unsigned integers"))
    };
    Ok(Rational::new(parse(num)?, parse(den)?))
}

fn parse_int<T: std::str::FromStr>(
    field: &str,
    value: Option<&str>,
) -> Result<Option<T>, ParseError> {
    value
        .map(|v| {
            v.parse()
                .map_err(|_| bad(field, v, "expected an unsigned integer"))
        })
        .transpose()
}

/// A non-negative number of seconds with at most nine decimals, read exactly.
fn parse_duration(field: &str, value: Option<&str>) -> Result<Option<Duration>, ParseError> {
    let Some(value) = value else { return Ok(None) };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (whole, fraction) = match value.split_once('.') {
        Some((whole, fraction)) if digits(fraction) => (whole, fraction),
        Some(_) => ("", ""),
        None => (value, ""),
    };
    if !digits(whole) || fraction.len() > 9 {
        return Err(bad(
            field,
            value,
            "expected seconds with at most nine decimals",
        ));
    }
    let secs: u64 = whole
        .parse()
        .map_err(|_| bad(field, value, "too many seconds"))?;
    let nanos = format!("{fraction:0<9}")
        .parse::<u32>()
        .map_err(|_| bad(field, value, "expected seconds with at most nine decimals"))?;
    Ok(Some(Duration::new(secs, nanos)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_read_exactly() {
        let d = |v| parse_duration("d", Some(v));
        assert_eq!(
            d("19.931667").unwrap(),
            Some(Duration::new(19, 931_667_000))
        );
        assert_eq!(d("2").unwrap(), Some(Duration::from_secs(2)));
        assert_eq!(d("0.000000001").unwrap(), Some(Duration::from_nanos(1)));
        assert_eq!(parse_duration("d", None).unwrap(), None);
        for bad in ["", ".5", "1.", "-1.0", "1.0000000001", "1e3", "N/A"] {
            assert!(d(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn zero_rationals_are_unknown() {
        let r = |v| parse_rational("r", Some(v)).unwrap();
        assert_eq!(r("15/1"), Some(Rational { num: 15, den: 1 }));
        assert_eq!(r("0/0"), None);
        assert_eq!(r("0/1"), None);
        assert_eq!(r("1/0"), None);
        assert!(parse_rational("r", Some("15")).is_err());
        assert!(parse_rational("r", Some("-1/2")).is_err());
    }
}
