//! Parsing of hotspot lists (`RLST`), cursor lists (`HINT`) and cursor hot points
//! (`CLRC`), described in `docs/formats/hotspots.md`.
//!
//! A hotspot record starts with seven words: kind, flags, rectangle and destination.
//! What follows depends on the kind and is kept as raw words; the parser only works out
//! its length, so that every record and every resource is consumed exactly.

use thiserror::Error;

/// Kinds whose records are only the seven header words.
pub(crate) const PLAIN_KINDS: [u16; 6] = [0, 1, 2, 3, 4, 14];
/// A record with a script.
pub(crate) const ACTION: u16 = 5;
/// A record with a script, a movie path and seven more words.
pub(crate) const MOVIE: u16 = 6;
/// Records with a variable and a list of sub-records.
pub(crate) const SWITCH: u16 = 7;
/// A switch followed by a variable and a list of images.
pub(crate) const IMAGE_SWITCH: u16 = 8;
/// Image switches followed by seven words, three words and three counted lists.
pub(crate) const SLIDER: u16 = 10;
pub(crate) const DRAG: u16 = 11;
pub(crate) const DRAG_FRAMES: u16 = 12;
/// A record with two more words.
pub(crate) const HOVER: u16 = 13;

/// The word that marks a sub-image without a rectangle and a conditional cursor.
const MARKER: u16 = 0xFFFF;

/// A rectangle in source pixels, as stored: signed, and not clamped to the card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rect {
    /// The left edge.
    pub left: i16,
    /// The top edge.
    pub top: i16,
    /// The right edge.
    pub right: i16,
    /// The bottom edge.
    pub bottom: i16,
}

/// A parsed hotspot list (`RLST`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HotspotList {
    /// The hotspots, as many as the count word says, in the order stored.
    pub hotspots: Vec<Hotspot>,
    /// Words after the last counted record. One list on the known disc has a whole
    /// further record here; the others have none.
    pub trailing: Vec<u16>,
}

/// One record of a hotspot list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hotspot {
    /// The position in the list, counted from 0; cursor lists refer to it.
    pub index: u16,
    /// Word 0: what the hotspot does, and so the layout of the payload.
    pub kind: u16,
    /// Word 1, kept raw; its bits are not all known.
    pub flags: u16,
    /// Words 2–5: the clickable area.
    pub rect: Rect,
    /// Word 6: for most kinds a card ID, 0 for none; for kind 13 something else.
    pub destination: u16,
    /// The words after word 6, raw: scripts, movie paths, image lists and so on.
    pub payload: Vec<u16>,
}

impl Hotspot {
    /// The card a plain go-to-card hotspot (kinds 0–4 and 14, with no payload) leads
    /// to, if it names one.
    pub fn go_to_card(&self) -> Option<u16> {
        (PLAIN_KINDS.contains(&self.kind) && self.destination != 0).then_some(self.destination)
    }
}

/// A parsed cursor list (`HINT`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorList {
    /// The entries, as many as the count word says, in the order stored.
    pub entries: Vec<CursorHint>,
    /// Words after the last counted entry. A few lists on the known disc have further
    /// entries or a zero word here.
    pub trailing: Vec<u16>,
}

/// The cursor shown over one hotspot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CursorHint {
    /// The [`Hotspot::index`] of the hotspot.
    pub hotspot: u16,
    /// The cursor.
    pub cursor: CursorChoice,
}

/// A cursor, or a variable that picks one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CursorChoice {
    /// Always the same cursor.
    Fixed(Cursor),
    /// The `0xFFFF` marker: a game variable whose value picks one of the cursors.
    Conditional {
        /// The variable.
        variable: u16,
        /// The cursors, in the order stored.
        cursors: Vec<Cursor>,
    },
}

/// A cursor ID. The named ones were identified by looking at the cursor images, which
/// have the same IDs and meanings in every archive that has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cursor {
    /// 0: the default cursor.
    Default,
    /// 100: a hand pointing up.
    Pointer,
    /// 200: the same image as 100, used on hotspots that move forward.
    Forward,
    /// 300: a hand pointing down.
    Back,
    /// 400: a hand pointing left.
    TurnLeft,
    /// 500: a hand pointing right.
    TurnRight,
    /// 600: an open hand.
    OpenHand,
    /// 700: a closed hand.
    ClosedHand,
    /// 800: a hand holding a white page.
    WhitePage,
    /// 801: a hand holding a red page.
    RedPage,
    /// 802: a hand holding a blue page.
    BluePage,
    /// 900: a hand holding an unlit match.
    MatchUnlit,
    /// 901: a hand holding a lit match.
    MatchLit,
    /// 902: a hand holding a burnt match.
    MatchBurnt,
    /// 903: a hand holding a key.
    Key,
    /// 904: two green arrows in a circle.
    GreenArrows,
    /// 905: two red arrows in a circle.
    RedArrows,
    /// 999: a lightning bolt, on zip-mode hotspots.
    Zip,
    /// Any other ID.
    Other(u16),
}

const NAMED_CURSORS: [(u16, Cursor); 18] = [
    (0, Cursor::Default),
    (100, Cursor::Pointer),
    (200, Cursor::Forward),
    (300, Cursor::Back),
    (400, Cursor::TurnLeft),
    (500, Cursor::TurnRight),
    (600, Cursor::OpenHand),
    (700, Cursor::ClosedHand),
    (800, Cursor::WhitePage),
    (801, Cursor::RedPage),
    (802, Cursor::BluePage),
    (900, Cursor::MatchUnlit),
    (901, Cursor::MatchLit),
    (902, Cursor::MatchBurnt),
    (903, Cursor::Key),
    (904, Cursor::GreenArrows),
    (905, Cursor::RedArrows),
    (999, Cursor::Zip),
];

impl Cursor {
    /// The cursor with the ID.
    pub fn from_id(id: u16) -> Self {
        NAMED_CURSORS
            .iter()
            .find(|(i, _)| *i == id)
            .map_or(Self::Other(id), |(_, c)| *c)
    }

    /// The cursor's ID: 0 for [`Cursor::Default`], otherwise the ID of its `WDIB` and
    /// `CLRC`.
    pub fn id(self) -> u16 {
        match self {
            Self::Other(id) => id,
            named => NAMED_CURSORS
                .iter()
                .find(|(_, c)| *c == named)
                .map_or(0, |(i, _)| *i),
        }
    }
}

/// A cursor's hot point (`CLRC`): the pixel of the cursor image that points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotPoint {
    /// Pixels from the left of the image.
    pub x: u16,
    /// Pixels from the top of the image.
    pub y: u16,
}

/// Errors from parsing `RLST`, `HINT` and `CLRC` resources.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum HotspotError {
    /// The resource has an odd number of bytes.
    #[error("resource has an odd length of {0} bytes")]
    OddLength(usize),

    /// A field runs past the end of the resource.
    #[error("resource ends inside the {field} at byte {offset}")]
    Truncated {
        /// The field being read.
        field: &'static str,
        /// The byte offset of the missing word.
        offset: usize,
    },

    /// A hotspot record has a kind whose layout is not known.
    #[error("unknown hotspot kind {kind} at byte {offset}")]
    Kind {
        /// The kind word.
        kind: u16,
        /// Its byte offset.
        offset: usize,
    },

    /// A sub-record of a switch is itself a switch.
    #[error("nested switch of kind {kind} at byte {offset}")]
    NestedSwitch {
        /// The kind word.
        kind: u16,
        /// Its byte offset.
        offset: usize,
    },

    /// A hot point resource is not two words long.
    #[error("hot point resource has {0} bytes, not 4")]
    HotPointLength(usize),
}

/// A cursor over the words of a resource.
struct Words<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> Words<'a> {
    fn new(data: &'a [u8]) -> Result<Self, HotspotError> {
        if data.len().is_multiple_of(2) {
            Ok(Self { data, offset: 0 })
        } else {
            Err(HotspotError::OddLength(data.len()))
        }
    }

    fn next(&mut self, field: &'static str) -> Result<u16, HotspotError> {
        let word = self
            .data
            .get(self.offset..self.offset + 2)
            .ok_or(HotspotError::Truncated {
                field,
                offset: self.offset,
            })?;
        self.offset += 2;
        Ok(u16::from_le_bytes([word[0], word[1]]))
    }

    fn skip(&mut self, count: usize, field: &'static str) -> Result<(), HotspotError> {
        for _ in 0..count {
            self.next(field)?;
        }
        Ok(())
    }

    /// A count word and that many words.
    fn counted(&mut self, field: &'static str) -> Result<(), HotspotError> {
        let count = self.next(field)?;
        self.skip(count.into(), field)
    }

    fn list(&mut self, count: u16, field: &'static str) -> Result<Vec<u16>, HotspotError> {
        (0..count).map(|_| self.next(field)).collect()
    }

    /// The words from `start` to the current offset.
    fn since(&self, start: usize) -> Vec<u16> {
        self.data[start..self.offset]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&w| u16::from_le_bytes(w))
            .collect()
    }
}

impl HotspotList {
    /// Parses the bytes of an `RLST` resource.
    pub fn parse(data: &[u8]) -> Result<Self, HotspotError> {
        let mut words = Words::new(data)?;
        let count = words.next("hotspot count")?;
        let hotspots = (0..count)
            .map(|index| hotspot(&mut words, index))
            .collect::<Result<_, _>>()?;
        let start = words.offset;
        words.offset = data.len();
        Ok(Self {
            hotspots,
            trailing: words.since(start),
        })
    }
}

fn hotspot(words: &mut Words<'_>, index: u16) -> Result<Hotspot, HotspotError> {
    const FIELD: &str = "hotspot record";
    let offset = words.offset;
    let kind = words.next(FIELD)?;
    let flags = words.next(FIELD)?;
    let mut edge = || words.next(FIELD).map(|w| w.cast_signed());
    let rect = Rect {
        left: edge()?,
        top: edge()?,
        right: edge()?,
        bottom: edge()?,
    };
    let destination = words.next(FIELD)?;
    let start = words.offset;
    payload(words, kind, offset, true)?;
    Ok(Hotspot {
        index,
        kind,
        flags,
        rect,
        destination,
        payload: words.since(start),
    })
}

/// Skips the words that follow the header of a record of the kind. Sub-records of a
/// switch have no flags, rectangle or destination, and may not be switches themselves.
fn payload(
    words: &mut Words<'_>,
    kind: u16,
    offset: usize,
    top_level: bool,
) -> Result<(), HotspotError> {
    const FIELD: &str = "hotspot payload";
    match kind {
        k if PLAIN_KINDS.contains(&k) => {}
        ACTION => script(words)?,
        MOVIE => {
            script(words)?;
            string(words)?;
            words.skip(7, FIELD)?;
        }
        HOVER => words.skip(2, FIELD)?,
        SWITCH | IMAGE_SWITCH | SLIDER | DRAG | DRAG_FRAMES => {
            if !top_level {
                return Err(HotspotError::NestedSwitch { kind, offset });
            }
            words.next(FIELD)?;
            let count = words.next(FIELD)?;
            for _ in 0..count {
                let sub_offset = words.offset;
                let sub = words.next(FIELD)?;
                payload(words, sub, sub_offset, false)?;
            }
            if kind != SWITCH {
                words.next(FIELD)?;
                let images = words.next(FIELD)?;
                for _ in 0..images {
                    words.next(FIELD)?;
                    if words.next(FIELD)? != MARKER {
                        words.skip(3, FIELD)?;
                    }
                }
            }
            if matches!(kind, SLIDER | DRAG | DRAG_FRAMES) {
                words.skip(10, FIELD)?;
                for _ in 0..3 {
                    words.counted(FIELD)?;
                }
            }
            match kind {
                SLIDER => words.skip(1, FIELD)?,
                DRAG_FRAMES => words.skip(6, FIELD)?,
                _ => {}
            }
        }
        _ => return Err(HotspotError::Kind { kind, offset }),
    }
    Ok(())
}

/// A script: a count, then that many entries of an opcode, a variable, an argument
/// count and the arguments.
fn script(words: &mut Words<'_>) -> Result<(), HotspotError> {
    const FIELD: &str = "script";
    let count = words.next(FIELD)?;
    for _ in 0..count {
        words.skip(2, FIELD)?;
        words.counted(FIELD)?;
    }
    Ok(())
}

/// A NUL-terminated string, padded to a whole word.
fn string(words: &mut Words<'_>) -> Result<(), HotspotError> {
    loop {
        let [a, b] = words.next("movie path")?.to_le_bytes();
        if a == 0 || b == 0 {
            return Ok(());
        }
    }
}

impl CursorList {
    /// Parses the bytes of a `HINT` resource.
    pub fn parse(data: &[u8]) -> Result<Self, HotspotError> {
        const FIELD: &str = "cursor entry";
        let mut words = Words::new(data)?;
        let count = words.next("cursor count")?;
        let entries = (0..count)
            .map(|_| {
                let hotspot = words.next(FIELD)?;
                let cursor = match words.next(FIELD)? {
                    MARKER => {
                        let variable = words.next(FIELD)?;
                        let count = words.next(FIELD)?;
                        let ids = words.list(count, FIELD)?;
                        CursorChoice::Conditional {
                            variable,
                            cursors: ids.into_iter().map(Cursor::from_id).collect(),
                        }
                    }
                    id => CursorChoice::Fixed(Cursor::from_id(id)),
                };
                Ok(CursorHint { hotspot, cursor })
            })
            .collect::<Result<_, _>>()?;
        let start = words.offset;
        words.offset = data.len();
        Ok(Self {
            entries,
            trailing: words.since(start),
        })
    }
}

impl HotPoint {
    /// Parses the bytes of a `CLRC` resource: x, then y.
    pub fn parse(data: &[u8]) -> Result<Self, HotspotError> {
        match *data {
            [x0, x1, y0, y1] => Ok(Self {
                x: u16::from_le_bytes([x0, x1]),
                y: u16::from_le_bytes([y0, y1]),
            }),
            _ => Err(HotspotError::HotPointLength(data.len())),
        }
    }
}
