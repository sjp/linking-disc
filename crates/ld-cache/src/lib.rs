//! The work cache shared by the pipeline stages, and the deterministic JSON writer used
//! for every machine-readable output.
//!
//! Each run of a stage is described by a [`StageRun`]: the stage name and version, the
//! content hashes of its inputs, the settings that affect its output and the versions of
//! the external tools it uses. Its SHA-256 is the cache key, and the output lives in
//! `<work root>/<stage>/<key>/`:
//!
//! ```text
//! work/extract/3f1c…/
//!   files/          the stage's output files
//!   manifest.json   the run, and the SHA-256, size and any recorded details of
//!                   every output file
//!   complete        written last; an entry without it is never a hit
//! ```
//!
//! An entry is built in a temporary sibling directory and renamed into place, so an
//! interrupted run leaves no entry behind. The work root is always passed in by the
//! caller; this crate never looks for it.
//!
//! External tools are pinned to exact versions, checked before use and run in a fixed
//! environment through [`ExternalTool`]; see [`tools`].

mod digest;
mod error;
pub mod fs;
pub mod json;
mod key;
mod store;
pub mod tools;

pub use digest::Digest;
pub use error::{Error, Result};
pub use json::Json;
pub use key::StageRun;
pub use store::{Cache, Entry, Pending};
pub use tools::{ExternalTool, ToolPin};
