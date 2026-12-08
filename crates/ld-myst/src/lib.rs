//! The Myst game model, above the DVD-agnostic IR.
//!
//! A [`Stack`] is one age's archive read into cards: each card's `VIEW`, its hotspots
//! with their cursors and decoded actions, and its `INIT` and `EXIT` scripts.
//! [`NavGraph`] is the stack's navigation graph: which card each hotspot leads to with
//! every variable at 0, the class of each hotspot, and the cards reachable from the
//! start card ([`start_card`]). [`NavGraph::to_json`] and [`NavGraph::to_dot`] write it
//! out for checking by eye.

mod error;
mod nav;
mod output;
mod stack;

pub use error::Error;
pub use nav::{Edge, HotspotClass, NavGraph, NavHotspot, start_card};
pub use stack::{Card, Hotspot, Stack};
