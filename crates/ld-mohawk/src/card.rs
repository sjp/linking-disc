//! Parsing of card (`VIEW`) resources, described in `docs/formats/cards.md`.
//!
//! A card resource is a sequence of little-endian words with several variable-length
//! fields. [`Card::parse`] reads every word into a typed field, keeping the words whose
//! meaning is not known as they are, and fails unless the fields use up the resource
//! exactly.

use thiserror::Error;

/// Marker words of the sound field.
const NO_CHANGE: u16 = 0xFFFF;
const SET_VOLUME: u16 = 0xFFFE;
const STOP: u16 = 0xFFFD;
const CONDITIONAL: u16 = 0xFFFC;

/// A parsed card resource.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// The first word: 0 or 1 on the known disc, meaning not known.
    pub unknown_0x00: u16,
    /// The card's image.
    pub image: CardImage,
    /// What the card does with sound when it is shown.
    pub sound: CardSound,
    /// The resource list.
    pub resources: Vec<CardResource>,
    /// The ID of the card's hotspot list (`RLST`), if any.
    pub hotspots: Option<u16>,
    /// The ID of the card's cursor list (`HINT`), if any.
    pub cursors: Option<u16>,
    /// The ID of the card's open script (`INIT`), if any.
    pub open_script: Option<u16>,
    /// The ID of the card's close script (`EXIT`), if any.
    pub close_script: Option<u16>,
    /// How many zero words follow the close script ID. One card on the known disc has
    /// one; the others have none.
    pub padding_words: usize,
}

/// The image field of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardImage {
    /// Image mode 0: one image ID.
    Single(u16),
    /// Image mode 1: a game variable whose value picks one of the images.
    Conditional {
        /// The variable.
        variable: u16,
        /// The image IDs, in the order stored.
        images: Vec<u16>,
    },
}

/// The sound field of a card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardSound {
    /// One action.
    Action(SoundAction),
    /// The `0xFFFC` marker: a game variable whose value picks one of the actions.
    Conditional {
        /// The variable.
        variable: u16,
        /// The actions, in the order stored.
        actions: Vec<SoundAction>,
    },
}

/// One sound action. The meanings of the markers are guesses from the data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundAction {
    /// The `0xFFFF` marker, with no extra word: no sound is named.
    NoChange,
    /// The `0xFFFE` marker and one word, which looks like a volume.
    SetVolume(u16),
    /// The `0xFFFD` marker, with no extra word.
    Stop,
    /// A sound ID (an `MSND` or `MJMP`) and one word, which looks like a volume.
    Play {
        /// The sound ID.
        id: u16,
        /// The word after it.
        volume: u16,
    },
}

/// One entry of a card's resource list. Kinds 1 and 4 name images and kinds 2 and 5
/// name sounds; what tells 1 from 4 and 2 from 5 is not known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardResource {
    /// Kind 1: an image ID.
    Image(u16),
    /// Kind 2: a sound ID.
    Sound(u16),
    /// Kind 3: a game variable and a list of IDs, one per value.
    Conditional {
        /// The variable.
        variable: u16,
        /// What the IDs name: 1 for images, 2 for sounds on the known disc.
        kind: u16,
        /// The IDs, in the order stored; `0xFFFF` appears among them.
        ids: Vec<u16>,
    },
    /// Another two-word kind (4 or 5): the kind and an ID.
    Other {
        /// The kind word.
        kind: u16,
        /// The ID.
        id: u16,
    },
}

/// Errors from [`Card::parse`].
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum CardError {
    /// The resource has an odd number of bytes.
    #[error("card resource has an odd length of {0} bytes")]
    OddLength(usize),

    /// A field runs past the end of the resource.
    #[error("card resource ends inside the {field} at byte {offset}")]
    Truncated {
        /// The field being read.
        field: &'static str,
        /// The byte offset of the missing word.
        offset: usize,
    },

    /// The image mode word is neither 0 nor 1.
    #[error("unknown image mode {mode} at byte 2")]
    ImageMode {
        /// The mode word.
        mode: u16,
    },

    /// A conditional sound block holds another one.
    #[error("nested conditional sound at byte {offset}")]
    NestedConditionalSound {
        /// The byte offset of the inner marker.
        offset: usize,
    },

    /// A resource list entry has a kind whose length is not known.
    #[error("unknown resource list entry kind {kind} at byte {offset}")]
    ResourceKind {
        /// The kind word.
        kind: u16,
        /// Its byte offset.
        offset: usize,
    },

    /// Words other than zero padding follow the close script ID.
    #[error("{count} unexpected bytes from byte {offset}")]
    TrailingData {
        /// The byte offset of the first unexpected word.
        offset: usize,
        /// How many bytes are left.
        count: usize,
    },
}

/// A cursor over the words of a resource.
struct Words<'a> {
    data: &'a [u8],
    offset: usize,
}

impl Words<'_> {
    fn peek(&self) -> Option<u16> {
        let word = self.data.get(self.offset..self.offset + 2)?;
        Some(u16::from_le_bytes([word[0], word[1]]))
    }

    fn next(&mut self, field: &'static str) -> Result<u16, CardError> {
        let word = self.peek().ok_or(CardError::Truncated {
            field,
            offset: self.offset,
        })?;
        self.offset += 2;
        Ok(word)
    }

    fn list(&mut self, count: u16, field: &'static str) -> Result<Vec<u16>, CardError> {
        (0..count).map(|_| self.next(field)).collect()
    }

    fn reference(&mut self, field: &'static str) -> Result<Option<u16>, CardError> {
        Ok(Some(self.next(field)?).filter(|&id| id != 0))
    }
}

impl Card {
    /// Parses the bytes of a `VIEW` resource.
    pub fn parse(data: &[u8]) -> Result<Self, CardError> {
        if !data.len().is_multiple_of(2) {
            return Err(CardError::OddLength(data.len()));
        }
        let mut words = Words { data, offset: 0 };
        let unknown_0x00 = words.next("first word")?;

        let image = match words.next("image mode")? {
            0 => CardImage::Single(words.next("image")?),
            1 => {
                let variable = words.next("conditional image")?;
                let count = words.next("conditional image")?;
                CardImage::Conditional {
                    variable,
                    images: words.list(count, "conditional image")?,
                }
            }
            mode => return Err(CardError::ImageMode { mode }),
        };

        let sound = if words.peek() == Some(CONDITIONAL) {
            words.offset += 2;
            let variable = words.next("conditional sound")?;
            let count = words.next("conditional sound")?;
            let actions = (0..count)
                .map(|_| sound_action(&mut words))
                .collect::<Result<_, _>>()?;
            CardSound::Conditional { variable, actions }
        } else {
            CardSound::Action(sound_action(&mut words)?)
        };

        let count = words.next("resource list")?;
        let resources = (0..count)
            .map(|_| resource(&mut words))
            .collect::<Result<_, _>>()?;

        let hotspots = words.reference("hotspot list ID")?;
        let cursors = words.reference("cursor list ID")?;
        let open_script = words.reference("open script ID")?;
        let close_script = words.reference("close script ID")?;

        let rest = &data[words.offset..];
        if rest.iter().any(|&b| b != 0) {
            return Err(CardError::TrailingData {
                offset: words.offset,
                count: rest.len(),
            });
        }

        Ok(Self {
            unknown_0x00,
            image,
            sound,
            resources,
            hotspots,
            cursors,
            open_script,
            close_script,
            padding_words: rest.len() / 2,
        })
    }
}

fn sound_action(words: &mut Words<'_>) -> Result<SoundAction, CardError> {
    let offset = words.offset;
    Ok(match words.next("sound")? {
        NO_CHANGE => SoundAction::NoChange,
        SET_VOLUME => SoundAction::SetVolume(words.next("sound")?),
        STOP => SoundAction::Stop,
        CONDITIONAL => return Err(CardError::NestedConditionalSound { offset }),
        id => SoundAction::Play {
            id,
            volume: words.next("sound")?,
        },
    })
}

fn resource(words: &mut Words<'_>) -> Result<CardResource, CardError> {
    const FIELD: &str = "resource list";
    let offset = words.offset;
    Ok(match words.next(FIELD)? {
        1 => CardResource::Image(words.next(FIELD)?),
        2 => CardResource::Sound(words.next(FIELD)?),
        3 => {
            let variable = words.next(FIELD)?;
            let count = words.next(FIELD)?;
            let kind = words.next(FIELD)?;
            CardResource::Conditional {
                variable,
                kind,
                ids: words.list(count, FIELD)?,
            }
        }
        kind @ (4 | 5) => CardResource::Other {
            kind,
            id: words.next(FIELD)?,
        },
        kind => return Err(CardError::ResourceKind { kind, offset }),
    })
}
