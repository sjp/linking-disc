//! Test-only builders for synthetic fixtures.
//!
//! No game data may be used in CI, so tests build the files they read in code. This
//! crate collects those builders. It is only ever a `[dev-dependencies]` entry.

pub mod iso;

pub use iso::{IsoBuilder, JolietLevel};
