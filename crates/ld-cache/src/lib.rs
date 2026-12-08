//! The work cache shared by the pipeline stages, and the deterministic JSON writer used
//! for every machine-readable output.

pub mod fs;
pub mod json;

pub use json::Json;
