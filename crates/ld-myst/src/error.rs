use thiserror::Error;

use ld_mohawk::{CardError, HotspotError, ScriptError, Tag};

/// Errors from reading a stack and building its navigation graph.
#[derive(Debug, Error)]
pub enum Error {
    /// The archive could not be read.
    #[error(transparent)]
    Archive(#[from] ld_mohawk::Error),

    /// A card's `VIEW` does not parse.
    #[error("VIEW {id}: {source}")]
    Card {
        /// The card ID.
        id: u16,
        /// Why.
        source: CardError,
    },

    /// A card names a resource that the archive does not have.
    #[error("card {card} names {tag} {id}, which the archive does not have")]
    Missing {
        /// The card ID.
        card: u16,
        /// The resource type.
        tag: Tag,
        /// The resource ID.
        id: u16,
    },

    /// A hotspot list or cursor list does not parse.
    #[error("{tag} {id}: {source}")]
    Hotspots {
        /// `RLST` or `HINT`.
        tag: Tag,
        /// The resource ID.
        id: u16,
        /// Why.
        source: HotspotError,
    },

    /// An `INIT` or `EXIT` script does not parse.
    #[error("{tag} {id}: {source}")]
    Script {
        /// `INIT` or `EXIT`.
        tag: Tag,
        /// The resource ID.
        id: u16,
        /// Why.
        source: ScriptError,
    },

    /// The start card given is not a card of the stack.
    #[error("start card {0} is not a card of the stack")]
    StartCard(u16),
}
