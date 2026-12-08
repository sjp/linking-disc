//! The stack model: an archive's cards with their hotspots, cursors and scripts.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use ld_mohawk::{
    Action, Archive, CardImage, CardResource, CursorChoice, CursorList, HotspotList, Script,
    ScriptError, Tag,
};

use crate::Error;

const VIEW: Tag = Tag(*b"VIEW");
const RLST: Tag = Tag(*b"RLST");
const HINT: Tag = Tag(*b"HINT");
const INIT: Tag = Tag(*b"INIT");
const EXIT: Tag = Tag(*b"EXIT");

/// The resource list kinds that name images (see `docs/formats/cards.md`).
const IMAGE_KINDS: [u16; 2] = [1, 4];
/// The ID in a conditional resource list entry that names nothing.
const NO_ID: u16 = 0xFFFF;

/// One age's archive, read into cards.
#[derive(Clone, Debug)]
pub struct Stack {
    /// The archive's file name without `.dat`, in lower case (`myst`, `stone`, …).
    pub name: String,
    /// The cards, by ID: one per `VIEW` resource.
    pub cards: BTreeMap<u16, Card>,
}

/// A card with everything it refers to.
#[derive(Clone, Debug)]
pub struct Card {
    /// The card ID, the ID of its `VIEW`.
    pub id: u16,
    /// The parsed `VIEW`.
    pub view: ld_mohawk::Card,
    /// The hotspots of the card's `RLST`, in list order.
    pub hotspots: Vec<Hotspot>,
    /// The card's `INIT` script, run when it is entered.
    pub init: Option<Script>,
    /// The card's `EXIT` script, run when it is left.
    pub exit: Option<Script>,
}

/// A hotspot with its cursor and what clicking it does.
#[derive(Clone, Debug)]
pub struct Hotspot {
    /// The record of the `RLST`.
    pub record: ld_mohawk::Hotspot,
    /// The cursor the `HINT` gives for it, if any.
    pub cursor: Option<CursorChoice>,
    /// Its decoded payload. Payloads that do not decode are kept as errors rather than
    /// failing the whole stack.
    pub action: Result<Action, ScriptError>,
}

impl Stack {
    /// Reads every card of the archive. `name` is the archive's file name without
    /// `.dat`; it is stored in lower case.
    pub fn read<R: Read + Seek>(name: &str, archive: &mut Archive<R>) -> Result<Self, Error> {
        let ids: Vec<u16> = archive.resources(VIEW).iter().map(|r| r.id()).collect();
        let mut cards = BTreeMap::new();
        for id in ids {
            cards.insert(id, read_card(archive, id)?);
        }
        Ok(Self {
            name: name.to_ascii_lowercase(),
            cards,
        })
    }
}

fn read_card<R: Read + Seek>(archive: &mut Archive<R>, id: u16) -> Result<Card, Error> {
    let view = ld_mohawk::Card::parse(&archive.read(VIEW, id)?)
        .map_err(|source| Error::Card { id, source })?;
    let mut read = |tag: Tag, rid: Option<u16>| -> Result<Option<Vec<u8>>, Error> {
        let Some(rid) = rid else { return Ok(None) };
        if archive.resource(tag, rid).is_none() {
            return Err(Error::Missing {
                card: id,
                tag,
                id: rid,
            });
        }
        Ok(Some(archive.read(tag, rid)?))
    };
    let list = match read(RLST, view.hotspots)? {
        Some(data) => HotspotList::parse(&data).map_err(|source| Error::Hotspots {
            tag: RLST,
            id: view.hotspots.unwrap_or_default(),
            source,
        })?,
        None => HotspotList {
            hotspots: Vec::new(),
            trailing: Vec::new(),
        },
    };
    let cursors = match read(HINT, view.cursors)? {
        Some(data) => CursorList::parse(&data).map_err(|source| Error::Hotspots {
            tag: HINT,
            id: view.cursors.unwrap_or_default(),
            source,
        })?,
        None => CursorList {
            entries: Vec::new(),
            trailing: Vec::new(),
        },
    };
    let init = read(INIT, view.open_script)?
        .map(|data| Script::parse_init(&data))
        .transpose()
        .map_err(|source| Error::Script {
            tag: INIT,
            id: view.open_script.unwrap_or_default(),
            source,
        })?;
    let exit = read(EXIT, view.close_script)?
        .map(|data| Script::parse_exit(&data))
        .transpose()
        .map_err(|source| Error::Script {
            tag: EXIT,
            id: view.close_script.unwrap_or_default(),
            source,
        })?;
    let hotspots = list
        .hotspots
        .into_iter()
        .map(|record| Hotspot {
            cursor: cursors
                .entries
                .iter()
                .find(|e| e.hotspot == record.index)
                .map(|e| e.cursor.clone()),
            action: record.action(),
            record,
        })
        .collect();
    Ok(Card {
        id,
        view,
        hotspots,
        init,
        exit,
    })
}

impl Card {
    /// The image shown when every variable is 0: the card's single image, or the first
    /// of the images a variable picks from.
    pub fn default_image(&self) -> Option<u16> {
        match &self.view.image {
            CardImage::Single(id) => Some(*id),
            CardImage::Conditional { images, .. } => images.first().copied(),
        }
    }

    /// Every image the card names: its own, those a variable picks from, and those of
    /// its resource list.
    pub fn images(&self) -> BTreeSet<u16> {
        let mut images: BTreeSet<u16> = match &self.view.image {
            CardImage::Single(id) => [*id].into(),
            CardImage::Conditional { images, .. } => images.iter().copied().collect(),
        };
        for resource in &self.view.resources {
            match resource {
                CardResource::Image(id) => {
                    images.insert(*id);
                }
                CardResource::Other { kind, id } if IMAGE_KINDS.contains(kind) => {
                    images.insert(*id);
                }
                CardResource::Conditional { kind, ids, .. } if IMAGE_KINDS.contains(kind) => {
                    images.extend(ids.iter().copied().filter(|&id| id != NO_ID));
                }
                _ => {}
            }
        }
        images
    }
}

impl Hotspot {
    /// The hotspot's position in the card's `RLST`.
    pub fn index(&self) -> u16 {
        self.record.index
    }
}
