use thiserror::Error;

use ld_mohawk::{CardError, HotspotError, ImageError, ScriptError, Tag};

/// Errors from reading a stack, building its navigation graph and lowering it to the IR.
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

    /// The start card has no way on, so lowering would leave nothing.
    #[error("start card {0} is a dead end")]
    DeadStart(u16),

    /// Two ages lowered into one disc have a scene with the same ID.
    #[error("two ages have a scene {0}")]
    SceneClash(ld_ir::SceneId),

    /// Two ages lowered into one disc have a variable with the same ID and different
    /// ranges or lives.
    #[error("two ages have different variables {0}")]
    VariableClash(ld_ir::VariableId),

    /// No age was given to lower into a disc.
    #[error("no age to lower")]
    NoAges,

    /// A card to be lowered names no image.
    #[error("card {0} names no image")]
    NoImage(u16),

    /// A card image does not decode.
    #[error("{tag} {id}: {source}")]
    Image {
        /// `PICT` or `WDIB`.
        tag: Tag,
        /// The resource ID.
        id: u16,
        /// Why.
        source: ImageError,
    },

    /// A card would have more buttons than a DVD menu can hold.
    #[error("card {card} would have {buttons} buttons, more than the {max} a menu can hold", max = crate::MAX_BUTTONS)]
    TooManyButtons {
        /// The card ID.
        card: u16,
        /// The number of buttons.
        buttons: usize,
    },

    /// A card's look or a scene's buttons read more combinations of values than the
    /// lowering tries.
    #[error("card {card} reads {combinations} combinations of values, more than the {max} tried", max = crate::MAX_STATES)]
    TooManyStates {
        /// The card ID.
        card: u16,
        /// The number of combinations.
        combinations: usize,
    },

    /// The stills of a card's states differ in size.
    #[error("the stills of card {0} differ in size")]
    StillSizes(u16),

    /// A scene cannot be split into copies.
    #[error(transparent)]
    Split(#[from] ld_ir::SplitError),
}
