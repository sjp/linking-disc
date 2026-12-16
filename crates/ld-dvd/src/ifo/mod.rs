//! The DVD-Video information files (IFOs) and their backups (BUPs), written natively.
//!
//! A [`VideoTsLayout`] describes everything the IFOs hold: the first-play commands, the
//! video manager's menus, and for each titleset its menu domain and its title domain,
//! each a list of program chains ([`Pgc`]) with their navigation commands and the cells
//! they play, and the address of every cell and VOBU in the domain's VOB. [`write`]
//! turns it into the bytes of `VIDEO_TS.IFO` and of each `VTS_nn_0.IFO`
//! ([`IfoFiles`]); a BUP is the same bytes as its IFO. [`read`] reads them back into
//! the same layout, which is how tests compare them with other authoring tools' IFOs.
//!
//! The VOBs themselves are not written here: the layout gives only where their cells
//! and VOBUs are, counted in sectors from the start of the domain's VOB.
//!
//! # What is written
//!
//! - The video manager (`VIDEO_TS.IFO`): its management table with the first-play
//!   program chain, the title search pointers (one title per entry of each titleset's
//!   title domain), the menu program chains of the video manager in one language unit,
//!   the titleset attributes, and an empty cell address table and VOBU map, as the video
//!   manager has no VOB.
//! - Each titleset (`VTS_nn_0.IFO`): its management table, the chapter search pointers
//!   (one chapter per title), the title program chains, the menu program chains in one
//!   language unit, time maps without entries, and the cell address tables and VOBU
//!   maps of the menu and title VOBs.
//!
//! Every table starts on a sector. Each program chain's cells are its programs, one
//! each. Menus are in one language, English. The video is MPEG-2 at 4:3 in the layout's
//! standard, with at most one AC-3 mono stream and one subpicture stream per domain.
//! Nothing depends on anything but the layout, so the same layout always gives the same
//! bytes.

mod read;
mod write;

use std::fmt;
use std::fs;
use std::path::Path;

use ld_compile::NavCommand;
use ld_compile::nav::{EncodeError, MenuKind};
use ld_ir::VideoStandard;
use thiserror::Error;

pub use read::{ReadError, read};
pub use write::write;
pub(crate) use write::{frame_rate, time};

use crate::error::{IoContext, Result};

/// The size of a sector, in bytes.
pub const SECTOR: usize = 2048;

/// The most program chains in one domain (they are numbered with 15 bits).
pub const MAX_PGCS: usize = 0x7fff;

/// The most navigation commands in one program chain: pre, post and cell together.
pub const MAX_COMMANDS: usize = 128;

/// The most cells in one program chain.
pub const MAX_CELLS: usize = 255;

/// The most titlesets on a disc, and the most titles.
pub const MAX_TITLESETS: usize = 99;

/// The provider identifier written when the layout gives none.
pub const PROVIDER: &str = "linking-disc";

/// The still time of a cell or a program chain that waits until a button is
/// activated.
pub const STILL_FOREVER: u8 = 0xff;

/// One cell: part of the domain's VOB, played as one piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    /// The VOB it is in, counted from 1.
    pub vob_id: u16,
    /// The cell within that VOB, counted from 1.
    pub cell_id: u8,
    /// Its first sector, from the start of the domain's VOB.
    pub first_sector: u32,
    /// The first sector of its last VOBU.
    pub last_vobu_start: u32,
    /// Its last sector.
    pub last_sector: u32,
    /// How long it plays, in frames of the layout's standard.
    pub frames: u32,
    /// How long the last picture stays after it ends, in seconds;
    /// [`STILL_FOREVER`] until a button is activated.
    pub still_time: u8,
    /// The cell command run when it ends, counted from 1 in the chain's cell commands,
    /// or 0 for none.
    pub command: u8,
}

/// A program chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pgc {
    /// For a menu, the kind of menu it is the entry of, if any. A title's chain has
    /// none.
    pub entry: Option<MenuKind>,
    /// Commands run before the cells play.
    pub pre: Vec<NavCommand>,
    /// Commands run after the cells play.
    pub post: Vec<NavCommand>,
    /// Commands the cells run when they end ([`Cell::command`]).
    pub cell_commands: Vec<NavCommand>,
    /// The cells, in playing order.
    pub cells: Vec<Cell>,
    /// The subpicture palette: 16 colours as `0x00YYCrCb`.
    pub palette: [u32; 16],
    /// The chain the Return key goes to, or 0 for none.
    pub go_up: u16,
}

impl Pgc {
    /// A chain of `pre` commands only, with no cells and a black palette.
    pub fn commands(entry: Option<MenuKind>, pre: Vec<NavCommand>) -> Self {
        Pgc {
            entry,
            pre,
            post: Vec::new(),
            cell_commands: Vec::new(),
            cells: Vec::new(),
            palette: [BLACK; 16],
            go_up: 0,
        }
    }

    /// The number of commands, pre, post and cell together.
    pub fn command_count(&self) -> usize {
        self.pre.len() + self.post.len() + self.cell_commands.len()
    }
}

/// Black, as a palette entry.
pub const BLACK: u32 = 0x0010_8080;

/// The streams of a domain's VOB besides its video.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Streams {
    /// One AC-3 mono stream at 48 kHz.
    pub audio: bool,
    /// One subpicture stream.
    pub subpicture: bool,
}

/// A titleset's menu domain or title domain: its program chains, and the VOB they
/// play.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Domain {
    /// The program chains, chain 1 first. In a title domain each chain is a title.
    pub pgcs: Vec<Pgc>,
    /// The length of the domain's VOB in sectors; 0 for no VOB.
    pub vob_sectors: u32,
    /// The first sector of every VOBU in the VOB, in order.
    pub vobus: Vec<u32>,
    /// The streams of the VOB.
    pub streams: Streams,
}

/// A titleset.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TitlesetLayout {
    /// The menu domain, `VTS_nn_0.VOB`.
    pub menus: Domain,
    /// The title domain, `VTS_nn_1.VOB` onwards; every chain is a title of one chapter.
    pub titles: Domain,
}

/// Everything the IFOs of a disc hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoTsLayout {
    /// The video standard of every VOB.
    pub standard: VideoStandard,
    /// The provider identifier, at most 32 bytes.
    pub provider: String,
    /// The commands run when the disc is inserted.
    pub first_play: Vec<NavCommand>,
    /// The video manager's menu program chains. The video manager has no VOB, so they
    /// have commands only.
    pub manager_menus: Vec<Pgc>,
    /// The titlesets, titleset 1 first.
    pub titlesets: Vec<TitlesetLayout>,
}

/// The IFO files of a disc. Each BUP holds the same bytes as its IFO.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IfoFiles {
    /// `VIDEO_TS.IFO`.
    pub video_manager: Vec<u8>,
    /// `VTS_01_0.IFO` onwards.
    pub titlesets: Vec<Vec<u8>>,
}

impl IfoFiles {
    /// Writes every IFO and its BUP into `dir`, which must exist.
    pub fn write_to(&self, dir: &Path) -> Result<()> {
        let mut files = vec![("VIDEO_TS".to_owned(), &self.video_manager)];
        for (ifo, n) in self.titlesets.iter().zip(1..) {
            files.push((format!("VTS_{n:02}_0"), ifo));
        }
        for (stem, bytes) in files {
            for ext in ["IFO", "BUP"] {
                let path = dir.join(format!("{stem}.{ext}"));
                fs::write(&path, bytes).at(&path)?;
            }
        }
        Ok(())
    }
}

/// A program chain of the layout, for naming where something is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PgcAt {
    /// The first-play program chain.
    FirstPlay,
    /// A menu chain of the video manager, counted from 1.
    ManagerMenu(usize),
    /// A menu chain of a titleset.
    TitlesetMenu {
        /// The titleset, counted from 1.
        titleset: usize,
        /// The chain, counted from 1.
        pgc: usize,
    },
    /// A title chain of a titleset.
    Title {
        /// The titleset, counted from 1.
        titleset: usize,
        /// The chain, counted from 1.
        pgc: usize,
    },
}

impl fmt::Display for PgcAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PgcAt::FirstPlay => f.write_str("the first-play program chain"),
            PgcAt::ManagerMenu(n) => write!(f, "menu program chain {n} of the video manager"),
            PgcAt::TitlesetMenu { titleset, pgc } => {
                write!(f, "menu program chain {pgc} of titleset {titleset}")
            }
            PgcAt::Title { titleset, pgc } => {
                write!(f, "title program chain {pgc} of titleset {titleset}")
            }
        }
    }
}

/// A domain of the layout, for naming where something is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DomainAt {
    /// The video manager's menus.
    ManagerMenus,
    /// A titleset's menus.
    TitlesetMenus(usize),
    /// A titleset's titles.
    Titles(usize),
}

impl fmt::Display for DomainAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DomainAt::ManagerMenus => f.write_str("the video manager's menus"),
            DomainAt::TitlesetMenus(t) => write!(f, "the menus of titleset {t}"),
            DomainAt::Titles(t) => write!(f, "the titles of titleset {t}"),
        }
    }
}

/// Why a layout cannot be written.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum LayoutError {
    /// The disc has no titleset, or more than 99.
    #[error("a disc has 1 to {MAX_TITLESETS} titlesets, not {0}")]
    Titlesets(usize),
    /// The disc has more than 99 titles.
    #[error("a disc has at most {MAX_TITLESETS} titles, not {0}")]
    Titles(usize),
    /// A titleset has no title.
    #[error("titleset {0} has no title")]
    NoTitle(usize),
    /// A domain has more program chains than can be numbered.
    #[error("{domain} has {pgcs} program chains; a domain has at most {MAX_PGCS}")]
    TooManyPgcs {
        /// The domain.
        domain: DomainAt,
        /// Its number of chains.
        pgcs: usize,
    },
    /// A program chain has more than 128 commands.
    #[error("{0} has {1} commands; a program chain has at most {MAX_COMMANDS}")]
    TooManyCommands(PgcAt, usize),
    /// A program chain has more than 255 cells.
    #[error("{0} has {1} cells; a program chain has at most {MAX_CELLS}")]
    TooManyCells(PgcAt, usize),
    /// A command cannot be encoded.
    #[error("{0}: {1}")]
    Encode(PgcAt, EncodeError),
    /// A chain is the entry of a kind of menu its domain cannot have: the title menu
    /// outside the video manager, another kind inside it, or any kind in a title
    /// domain.
    #[error("{0} cannot be the entry of the {1:?} menu")]
    WrongEntry(PgcAt, MenuKind),
    /// Two chains of a domain are the entry of the same kind of menu.
    #[error("{domain} has two entries for the {kind:?} menu")]
    DuplicateEntry {
        /// The domain.
        domain: DomainAt,
        /// The kind of menu.
        kind: MenuKind,
    },
    /// A chain of the video manager or the first-play chain has cells, but the video
    /// manager has no VOB.
    #[error("{0} has cells, but the video manager has no VOB")]
    ManagerCells(PgcAt),
    /// A cell lies outside its domain's VOB, ends before it starts, or its last VOBU is
    /// not one of the domain's VOBUs within it.
    #[error(
        "{at}: cell {vob_id}/{cell_id} does not fit the VOB of {vob_sectors} sectors and its VOBUs"
    )]
    BadCell {
        /// The chain.
        at: PgcAt,
        /// The cell's VOB.
        vob_id: u16,
        /// The cell's number in its VOB.
        cell_id: u8,
        /// The length of the domain's VOB.
        vob_sectors: u32,
    },
    /// Two chains play the same cell at different addresses.
    #[error("{domain}: cell {vob_id}/{cell_id} is given two different addresses")]
    CellAddresses {
        /// The domain.
        domain: DomainAt,
        /// The cell's VOB.
        vob_id: u16,
        /// The cell's number in its VOB.
        cell_id: u8,
    },
    /// A cell names a cell command the chain does not have.
    #[error("{0}: a cell runs cell command {1}, which the chain does not have")]
    NoCellCommand(PgcAt, u8),
    /// The VOBUs of a domain do not start at sector 0 and rise within the VOB.
    #[error("{0}: the VOBUs must start at sector 0 and rise within the VOB")]
    BadVobus(DomainAt),
    /// A title plays for a second or more, which needs time map entries.
    #[error("{0} plays for {1} frames; titles of a second or more are not supported")]
    LongTitle(PgcAt, u32),
    /// The provider identifier is longer than 32 bytes.
    #[error("the provider identifier {0:?} is longer than 32 bytes")]
    Provider(String),
}
