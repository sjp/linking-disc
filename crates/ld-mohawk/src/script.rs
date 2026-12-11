//! Decoding of scripts: the card scripts in `INIT` and `EXIT` resources and the scripts
//! inside hotspot records, described in `docs/formats/scripts.md`.
//!
//! A script is a count, then that many entries. Every entry has an opcode, a variable, an
//! argument count and the arguments; entries of card scripts also start with a target
//! word, and those of `EXIT` scripts end with a tail word. The decoder names the opcodes
//! whose meaning has been worked out ([`Opcode`]) and keeps every word, so nothing is
//! lost for the opcodes that are not understood yet.

use thiserror::Error;

use crate::Hotspot;
use crate::hotspot::{
    ACTION, DRAG, DRAG_FRAMES, HOVER, IMAGE_SWITCH, MOVIE, PLAIN_KINDS, SLIDER, SWITCH,
};

/// The number of fixed words after the movie path of a kind-6 record.
const MOVIE_WORDS: usize = 7;

/// Where a script is stored, which decides the layout of its entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ScriptKind {
    /// Inside a hotspot record: opcode, variable, argument count, arguments.
    Hotspot,
    /// An `INIT` resource, run when the card is entered: a target word, then as
    /// [`ScriptKind::Hotspot`].
    Init,
    /// An `EXIT` resource, run when the card is left: as [`ScriptKind::Init`], then a
    /// tail word.
    Exit,
}

/// A decoded script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    /// The entries, as many as the count word says, in the order stored.
    pub entries: Vec<ScriptEntry>,
    /// Words of an `INIT` or `EXIT` resource after the last counted entry. A few
    /// resources on the known disc end with one zero word; scripts inside hotspot
    /// records never have any.
    pub trailing: Vec<u16>,
}

/// One entry of a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptEntry {
    /// The first word of an `INIT` or `EXIT` entry, `None` in hotspot scripts. Usually
    /// 0; otherwise it names a hotspot of the card, mostly a switch (*guess*: the hotspot
    /// the entry acts on).
    pub target: Option<u16>,
    /// What the entry does.
    pub opcode: Opcode,
    /// The variable the entry reads or writes, 0 for most opcodes.
    pub var: u16,
    /// The arguments, as many as the argument count word says.
    pub args: Vec<u16>,
    /// The last word of an `EXIT` entry, `None` otherwise. 1 on all but two entries on
    /// the known disc, which have 2; its meaning is not known.
    pub tail: Option<u16>,
}

/// The opcode of a script entry.
///
/// The names follow what the entries do on the known disc, worked out from their
/// arguments and from the hotspots, cursors and cards they appear with;
/// `docs/formats/scripts.md` gives the evidence and how sure each one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Opcode {
    /// 0: flip the variable between 0 and 1.
    ToggleVariable,
    /// 1: set the variable to the argument.
    SetVariable,
    /// 2: go to the hotspot's destination card or to the argument card, depending on
    /// the variable.
    ChooseCard,
    /// 3: take the page whose cursor ID is the argument, with the variable holding the
    /// page's state.
    TakePage,
    /// 4: redraw the card.
    Redraw,
    /// 6: go to the hotspot's destination card.
    GoToDestination,
    /// 7: go to the hotspot's destination card, turning right.
    GoToDestinationRight,
    /// 8: go to the hotspot's destination card, turning left.
    GoToDestinationLeft,
    /// 12: as [`Opcode::ChooseCard`], turning right.
    ChooseCardRight,
    /// 13: as [`Opcode::ChooseCard`], turning left.
    ChooseCardLeft,
    /// 16: go to the card given by the first argument.
    ChangeCardDirect,
    /// 17: go to the card given by the first argument with the transition given by the
    /// second, remembering the card left.
    ZoomIn,
    /// 18: go back to the card remembered by [`Opcode::ZoomIn`], with the transition
    /// given by the argument.
    ZoomOut,
    /// 19: enable hotspots: a count, then hotspot indexes.
    EnableHotspots,
    /// 20: disable hotspots: a count, then hotspot indexes.
    DisableHotspots,
    /// 22: go to the hotspot's destination card, as [`Opcode::GoToDestination`].
    GoToDestinationAhead,
    /// 23: toggle hotspots: a count, then hotspot indexes.
    ToggleHotspots,
    /// 24: play the sound given by the argument.
    PlaySound,
    /// 26: stop the sound playing.
    StopSound,
    /// 27: play the sound given by the argument and wait for it to end.
    PlaySoundAndWait,
    /// 28: copy a rectangle of the drawing buffer to the screen.
    CopyToScreen,
    /// 29: draw part of an image: the image ID, a source rectangle and a position.
    DrawImage,
    /// 30: change the background sound: a sound ID and a volume.
    ChangeBackgroundSound,
    /// 31: play the sound picked by the variable's value from the arguments.
    PlaySoundForVariable,
    /// 34: go to the card given by the first argument, with the transition given by
    /// the second.
    ChangeCard,
    /// 35: draw the image given by the first argument, then go to the card given by the
    /// second with the transition given by the third.
    DrawImageAndChangeCard,
    /// 36: change the cursor to the cursor ID given by the argument.
    SetCursor,
    /// 37: hide the cursor.
    HideCursor,
    /// 38: show the cursor.
    ShowCursor,
    /// 39: wait for the number of milliseconds given by the argument.
    Pause,
    /// 40: link to another age: an age number, a card and a sound.
    ChangeStack,
    /// 41: go to the card given by the first argument, playing the sound given by the
    /// second, with an animated transition over a rectangle.
    ChangeCardWithSound,
    /// 43: remember the cursor.
    SaveCursor,
    /// 44: restore the cursor remembered by [`Opcode::SaveCursor`].
    RestoreCursor,
    /// 46: wait for the sound playing to end.
    WaitForSound,
    /// 100 and above: call a handler that the engine implements for the age. Handlers
    /// numbered in the 200s appear in `INIT` scripts and those in the 300s in `EXIT`
    /// scripts.
    Handler(u16),
    /// Any other opcode below 100.
    Unknown(u16),
}

/// The first opcode that calls an age-specific handler.
const FIRST_HANDLER: u16 = 100;

const NAMED_OPCODES: [(u16, Opcode); 35] = [
    (0, Opcode::ToggleVariable),
    (1, Opcode::SetVariable),
    (2, Opcode::ChooseCard),
    (3, Opcode::TakePage),
    (4, Opcode::Redraw),
    (6, Opcode::GoToDestination),
    (7, Opcode::GoToDestinationRight),
    (8, Opcode::GoToDestinationLeft),
    (12, Opcode::ChooseCardRight),
    (13, Opcode::ChooseCardLeft),
    (16, Opcode::ChangeCardDirect),
    (17, Opcode::ZoomIn),
    (18, Opcode::ZoomOut),
    (19, Opcode::EnableHotspots),
    (20, Opcode::DisableHotspots),
    (22, Opcode::GoToDestinationAhead),
    (23, Opcode::ToggleHotspots),
    (24, Opcode::PlaySound),
    (26, Opcode::StopSound),
    (27, Opcode::PlaySoundAndWait),
    (28, Opcode::CopyToScreen),
    (29, Opcode::DrawImage),
    (30, Opcode::ChangeBackgroundSound),
    (31, Opcode::PlaySoundForVariable),
    (34, Opcode::ChangeCard),
    (35, Opcode::DrawImageAndChangeCard),
    (36, Opcode::SetCursor),
    (37, Opcode::HideCursor),
    (38, Opcode::ShowCursor),
    (39, Opcode::Pause),
    (40, Opcode::ChangeStack),
    (41, Opcode::ChangeCardWithSound),
    (43, Opcode::SaveCursor),
    (44, Opcode::RestoreCursor),
    (46, Opcode::WaitForSound),
];

impl Opcode {
    /// The opcode with the code.
    pub fn from_code(code: u16) -> Self {
        NAMED_OPCODES.iter().find(|(c, _)| *c == code).map_or_else(
            || {
                if code >= FIRST_HANDLER {
                    Self::Handler(code)
                } else {
                    Self::Unknown(code)
                }
            },
            |(_, op)| *op,
        )
    }

    /// The opcode's code, as stored.
    pub fn code(self) -> u16 {
        match self {
            Self::Handler(code) | Self::Unknown(code) => code,
            named => NAMED_OPCODES
                .iter()
                .find(|(_, op)| *op == named)
                .map_or(0, |(c, _)| *c),
        }
    }
}

/// Where a script entry goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CardTarget {
    /// The destination card of the hotspot the script belongs to.
    Destination,
    /// A card of the same archive.
    Card(u16),
    /// The hotspot's destination or the card, depending on the variable (*guess*: the
    /// card when the variable is set).
    DestinationOr {
        /// The variable.
        variable: u16,
        /// The other card.
        card: u16,
    },
    /// The card remembered by the last [`Opcode::ZoomIn`].
    Remembered,
}

/// How a card change is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Transition {
    /// A turn to the right.
    TurnRight,
    /// A turn to the left.
    TurnLeft,
    /// A transition code, as stored; its meanings are not known yet.
    Code(u16),
}

/// A change of card made by a script entry, within the same archive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CardChange {
    /// Where to.
    pub target: CardTarget,
    /// How, if the entry says.
    pub transition: Option<Transition>,
}

impl ScriptEntry {
    /// The card this entry changes to, if it is one of the card-changing opcodes and
    /// has the arguments they need. Links to other ages ([`Opcode::ChangeStack`]) are
    /// not included.
    pub fn card_change(&self) -> Option<CardChange> {
        let arg = |i: usize| self.args.get(i).copied();
        let change = |target, transition| Some(CardChange { target, transition });
        let choose = || {
            arg(0).map(|card| CardTarget::DestinationOr {
                variable: self.var,
                card,
            })
        };
        match self.opcode {
            Opcode::GoToDestination | Opcode::GoToDestinationAhead => {
                change(CardTarget::Destination, None)
            }
            Opcode::GoToDestinationRight => {
                change(CardTarget::Destination, Some(Transition::TurnRight))
            }
            Opcode::GoToDestinationLeft => {
                change(CardTarget::Destination, Some(Transition::TurnLeft))
            }
            Opcode::ChooseCard => change(choose()?, None),
            Opcode::ChooseCardRight => change(choose()?, Some(Transition::TurnRight)),
            Opcode::ChooseCardLeft => change(choose()?, Some(Transition::TurnLeft)),
            Opcode::ChangeCard | Opcode::ChangeCardDirect | Opcode::ZoomIn => {
                change(CardTarget::Card(arg(0)?), arg(1).map(Transition::Code))
            }
            Opcode::ZoomOut => change(CardTarget::Remembered, arg(0).map(Transition::Code)),
            Opcode::DrawImageAndChangeCard => {
                change(CardTarget::Card(arg(1)?), arg(2).map(Transition::Code))
            }
            Opcode::ChangeCardWithSound => change(CardTarget::Card(arg(0)?), None),
            _ => None,
        }
    }
}

/// What clicking a hotspot does, decoded from its payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Nothing beyond going to the destination: the plain kinds 0–4 and 14.
    None,
    /// Kind 5: a script.
    Script(Script),
    /// Kind 6: a script, then a movie path and seven words.
    Movie {
        /// The script.
        script: Script,
        /// The movie path, such as `/qtw/…/….mov`.
        path: String,
        /// The seven words after the path, raw.
        words: Vec<u16>,
    },
    /// Kinds 7, 8 and 10–12: one branch per value of a variable.
    Switch {
        /// The variable whose value picks the branch (*guess*); `0xFFFF` on many
        /// records, which have at most one branch (*guess*: no variable).
        variable: u16,
        /// The branches, in the order stored; each is a [`Action::Script`] or an
        /// [`Action::Movie`].
        branches: Vec<Action>,
        /// The words after the branches, raw: image lists and, for kinds 10–12, the
        /// words that describe draggable controls.
        rest: Vec<u16>,
    },
    /// Kind 13: two words, kept raw.
    Words(Vec<u16>),
}

impl Action {
    /// Every script of the action: its own, then those of its branches, in order.
    pub fn scripts(&self) -> Vec<&Script> {
        match self {
            Self::None | Self::Words(_) => Vec::new(),
            Self::Script(script) | Self::Movie { script, .. } => vec![script],
            Self::Switch { branches, .. } => branches.iter().flat_map(Self::scripts).collect(),
        }
    }
}

impl Hotspot {
    /// Decodes the payload of the hotspot.
    pub fn action(&self) -> Result<Action, ScriptError> {
        let mut words = Words {
            words: &self.payload,
            index: 0,
        };
        let action = action(&mut words, self.kind, true)?;
        match words.words.len() - words.index {
            0 => Ok(action),
            left => Err(ScriptError::Leftover(left)),
        }
    }
}

/// Errors from decoding scripts and hotspot payloads.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum ScriptError {
    /// The resource has an odd number of bytes.
    #[error("resource has an odd length of {0} bytes")]
    OddLength(usize),

    /// A field runs past the end of the words.
    #[error("words end inside the {field} at word {index}")]
    Truncated {
        /// The field being read.
        field: &'static str,
        /// The index of the missing word.
        index: usize,
    },

    /// A hotspot has a kind whose layout is not known.
    #[error("unknown hotspot kind {0}")]
    Kind(u16),

    /// A branch of a switch is itself a switch.
    #[error("nested switch of kind {0}")]
    NestedSwitch(u16),

    /// A movie path has a byte that is not ASCII.
    #[error("movie path is not ASCII")]
    PathNotAscii,

    /// A hotspot payload is longer than its kind's layout.
    #[error("{0} words left after the payload")]
    Leftover(usize),
}

/// A cursor over words.
struct Words<'a> {
    words: &'a [u16],
    index: usize,
}

impl Words<'_> {
    fn next(&mut self, field: &'static str) -> Result<u16, ScriptError> {
        let word = *self.words.get(self.index).ok_or(ScriptError::Truncated {
            field,
            index: self.index,
        })?;
        self.index += 1;
        Ok(word)
    }

    fn take(&mut self, count: usize, field: &'static str) -> Result<Vec<u16>, ScriptError> {
        (0..count).map(|_| self.next(field)).collect()
    }
}

impl Script {
    /// Decodes the bytes of an `INIT` resource.
    pub fn parse_init(data: &[u8]) -> Result<Self, ScriptError> {
        Self::parse(data, ScriptKind::Init)
    }

    /// Decodes the bytes of an `EXIT` resource.
    pub fn parse_exit(data: &[u8]) -> Result<Self, ScriptError> {
        Self::parse(data, ScriptKind::Exit)
    }

    /// Decodes the bytes of a script of the kind: a whole `INIT` or `EXIT` resource, or
    /// a hotspot script on its own. Words after the counted entries are kept as
    /// [`Script::trailing`].
    pub fn parse(data: &[u8], kind: ScriptKind) -> Result<Self, ScriptError> {
        let (chunks, odd) = data.as_chunks::<2>();
        if !odd.is_empty() {
            return Err(ScriptError::OddLength(data.len()));
        }
        let all: Vec<u16> = chunks.iter().map(|&w| u16::from_le_bytes(w)).collect();
        let mut words = Words {
            words: &all,
            index: 0,
        };
        let mut script = script(&mut words, kind)?;
        script.trailing = all[words.index..].to_vec();
        Ok(script)
    }
}

/// A script: a count, then that many entries of the kind's layout.
fn script(words: &mut Words<'_>, kind: ScriptKind) -> Result<Script, ScriptError> {
    const FIELD: &str = "script entry";
    let count = words.next("script count")?;
    let entries = (0..count)
        .map(|_| {
            let target = match kind {
                ScriptKind::Hotspot => None,
                ScriptKind::Init | ScriptKind::Exit => Some(words.next(FIELD)?),
            };
            let opcode = Opcode::from_code(words.next(FIELD)?);
            let var = words.next(FIELD)?;
            let argc = words.next(FIELD)?;
            let args = words.take(argc.into(), FIELD)?;
            let tail = match kind {
                ScriptKind::Exit => Some(words.next(FIELD)?),
                ScriptKind::Hotspot | ScriptKind::Init => None,
            };
            Ok(ScriptEntry {
                target,
                opcode,
                var,
                args,
                tail,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(Script {
        entries,
        trailing: Vec::new(),
    })
}

/// The payload of a record or switch branch of the kind.
fn action(words: &mut Words<'_>, kind: u16, top_level: bool) -> Result<Action, ScriptError> {
    const FIELD: &str = "hotspot payload";
    Ok(match kind {
        k if PLAIN_KINDS.contains(&k) => Action::None,
        ACTION => Action::Script(script(words, ScriptKind::Hotspot)?),
        MOVIE => Action::Movie {
            script: script(words, ScriptKind::Hotspot)?,
            path: path(words)?,
            words: words.take(MOVIE_WORDS, FIELD)?,
        },
        HOVER => Action::Words(words.take(2, FIELD)?),
        SWITCH | IMAGE_SWITCH | SLIDER | DRAG | DRAG_FRAMES => {
            if !top_level {
                return Err(ScriptError::NestedSwitch(kind));
            }
            let variable = words.next(FIELD)?;
            let count = words.next(FIELD)?;
            let branches = (0..count)
                .map(|_| {
                    let sub = words.next(FIELD)?;
                    action(words, sub, false)
                })
                .collect::<Result<_, _>>()?;
            let rest = words.words[words.index..].to_vec();
            words.index = words.words.len();
            Action::Switch {
                variable,
                branches,
                rest,
            }
        }
        _ => return Err(ScriptError::Kind(kind)),
    })
}

/// A NUL-terminated ASCII string, padded to a whole word.
fn path(words: &mut Words<'_>) -> Result<String, ScriptError> {
    let mut text = String::new();
    loop {
        for byte in words.next("movie path")?.to_le_bytes() {
            if byte == 0 {
                return Ok(text);
            }
            if !byte.is_ascii() {
                return Err(ScriptError::PathNotAscii);
            }
            text.push(char::from(byte));
        }
    }
}
