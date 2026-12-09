//! The DVD-agnostic interactive IR.
//!
//! The IR is the boundary between the game and the DVD: nothing game-specific below it,
//! nothing DVD-specific above it. [`VideoStandard`] is the single place every output
//! resolution, frame rate, pixel aspect and bitrate comes from.
//!
//! A [`Disc`] is a set of [`Scene`]s, each a still ([`MediaRef`]) with [`Button`]s
//! whose [`Action`]s lead to other scenes. [`Disc::to_json`] writes it as JSON with
//! sorted keys for snapshot tests, and [`Disc::from_json`] reads it back.
//! [`Disc::validate`] reports every [`Problem`] that would make it unplayable.

mod ir;
mod json;
mod standard;
mod state;
mod validate;

pub use ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, MediaKind, MediaRef, Scene, SceneId,
    SourceRect, SourceSize,
};
pub use standard::{FrameSize, ParseStandardError, Rational, VideoStandard};
pub use state::{AtEnd, Comparison, Condition, Effect, Life, Variable, VariableId, Variant};
pub use validate::{Invalid, Problem};
