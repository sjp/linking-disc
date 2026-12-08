//! Media handling with the pinned ffmpeg tools.
//!
//! For now this is [`probe`], which describes a QuickTime movie (container, duration and
//! per-stream codec, picture size, frame rate and audio format) by running `ffprobe`,
//! and [`MovieInfo::to_json`], which writes that description as deterministic JSON.
//!
//! [`FrameGeometry`] maps source pictures and rectangles into the output frame of a
//! video standard, the same way for stills and for buttons.

mod error;
mod geometry;
mod json;
mod probe;

pub use error::{Error, ParseError, Result};
pub use geometry::{EmptySource, FrameGeometry, OutputRect};
pub use probe::{
    AudioInfo, FrameRate, MovieInfo, Rational, StreamInfo, StreamKind, VideoInfo, parse_ffprobe,
    probe,
};
