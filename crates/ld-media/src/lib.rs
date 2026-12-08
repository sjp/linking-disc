//! Media handling with the pinned ffmpeg tools.
//!
//! For now this is [`probe`], which describes a QuickTime movie (container, duration and
//! per-stream codec, picture size, frame rate and audio format) by running `ffprobe`.

mod error;
mod probe;

pub use error::{Error, ParseError, Result};
pub use probe::{
    AudioInfo, FrameRate, MovieInfo, Rational, StreamInfo, StreamKind, VideoInfo, parse_ffprobe,
    probe,
};
