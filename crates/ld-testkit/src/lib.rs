//! Test-only builders for synthetic fixtures.
//!
//! No game data may be used in CI, so tests build the files they read in code. This
//! crate collects those builders. It is only ever a `[dev-dependencies]` entry.

pub mod card;
pub mod game;
pub mod hotspot;
pub mod iso;
pub mod mohawk;
pub mod movie;
pub mod picture;
pub mod scratch;
pub mod script;
pub mod state;
pub mod variables;
pub mod video_ts;

pub use card::CardBuilder;
pub use hotspot::{CursorListBuilder, HotspotListBuilder};
pub use iso::{IsoBuilder, JolietLevel};
pub use mohawk::MohawkBuilder;
pub use scratch::ScratchDir;
pub use script::CardScriptBuilder;
pub use video_ts::VideoTsBuilder;
