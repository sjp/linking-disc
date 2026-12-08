//! The DVD-agnostic interactive IR.
//!
//! The IR is the boundary between the game and the DVD: nothing game-specific below it,
//! nothing DVD-specific above it. [`VideoStandard`] is the single place every output
//! resolution, frame rate, pixel aspect and bitrate comes from.

mod standard;

pub use standard::{FrameSize, ParseStandardError, Rational, VideoStandard};
