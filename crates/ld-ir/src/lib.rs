//! The DVD-agnostic interactive IR.
//!
//! The IR is the boundary between the game and the DVD: nothing game-specific below it,
//! nothing DVD-specific above it. [`VideoStandard`] is the single place every output
//! resolution, frame rate, pixel aspect and bitrate comes from.
//!
//! A [`Disc`] is a set of [`Scene`]s, each a still ([`MediaRef`]) with [`Button`]s
//! whose [`Action`]s lead to other scenes. A disc may also have [`Variable`]s: a scene's
//! still can then depend on a [`Condition`], a button can be shown only when one holds,
//! and buttons and scenes can apply [`Effect`]s, as set out [below](#state).
//! [`Disc::to_json`] writes a disc as JSON with sorted keys for snapshot tests, and
//! [`Disc::from_json`] reads it back. [`Disc::validate`] reports every [`Problem`] that
//! would make it unplayable.
//!
//! # State
//!
//! A disc with no [`Variable`]s is stateless: each scene shows its one still and every
//! button. Otherwise play keeps a value for each variable, starting at its initial
//! value, and:
//!
//! - entering a scene, at the start of play or through a button's `go_to`, first resets
//!   the [`Life::Local`] variables the move enters from outside their scenes, then
//!   applies the scene's `on_enter` effects in order;
//! - the scene then shows the still of its first variant whose condition holds, or its
//!   own `still` if none does, and the buttons whose `when` holds (or that have none);
//! - activating a button applies its effects in order, then either goes to its target
//!   (which enters it, as above, even when the target is the same scene) or, with no
//!   target, shows the same scene again in the new state without running `on_enter`.
//!
//! A disc with state may have [`Checkpoints`]: the scenes a save code can put play in,
//! and how loading a code sets the variables (the [`checkpoint`] module's
//! documentation gives the steps). Every variable a code does not keep takes its
//! initial value. It may also have [`Pages`]: the variables that hold the page the
//! player carries and the pages put in each book, which the pause menu's pages
//! screens show.
//!
//! A scene whose looks multiply with one variable can be split, unseen by the player,
//! into copies that each hold a range of the variable's values ([`Disc::split_scene`],
//! the [`split`] module).

pub mod checkpoint;
mod ir;
mod json;
pub mod pages;
pub mod split;
mod standard;
mod state;
mod validate;

pub use checkpoint::{Checkpoints, Kept, Region, Restore, bits_for};
pub use ir::{
    Action, Button, ButtonHint, ButtonId, Clip, ContentHash, Disc, HeldSound, MediaKind, MediaRef,
    Scene, SceneId, SourceRect, SourceSize,
};
pub use pages::{Book, BookPage, Page, Pages};
pub use split::{COPY_BUTTON_STEP, Split, SplitError};
pub use standard::{FrameSize, ParseStandardError, Rational, VideoStandard};
pub use state::{AtEnd, Comparison, Condition, Cue, Effect, Life, Variable, VariableId, Variant};
pub use validate::{Invalid, MAX_STATES_CHECKED, Place, Problem, Values};
