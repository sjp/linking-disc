//! The work cache shared by the pipeline stages, and the deterministic JSON writer used
//! for every machine-readable output.

mod digest;
pub mod fs;
pub mod json;
mod key;

pub use digest::Digest;
pub use json::Json;
pub use key::StageRun;
