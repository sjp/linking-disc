//! The Myst game model, above the DVD-agnostic IR.
//!
//! A [`Stack`] is one age's archive read into cards: each card's `VIEW`, its hotspots
//! with their cursors and decoded actions, and its `INIT` and `EXIT` scripts.

mod error;
mod stack;

pub use error::Error;
pub use stack::{Card, Hotspot, Stack};
