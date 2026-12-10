//! The handler index: every place a stack's data calls one of the engine's age handlers,
//! with the variable word and arguments of the call. `docs/handlers.md` describes what
//! the handlers do.
//!
//! Handlers are called from three places: script entries with an opcode of 100 or more
//! (in hotspot scripts and switch branches, `INIT` and `EXIT`), the three handler words
//! of a draggable control (hotspot kinds 10–12: mouse down, drag and mouse up) and the
//! two words of a hover area (kind 13: pointer enters and leaves). A handler word of 0
//! in a control or hover area calls nothing.

use std::collections::BTreeMap;

use ld_cache::Json;
use ld_mohawk::{Action, Opcode};

use crate::{ScriptPlace, Stack};

/// Hotspot kinds that are draggable controls.
const CONTROL_KINDS: [u16; 3] = [10, 11, 12];
/// Hotspot kind of a hover area.
pub(crate) const HOVER_KIND: u16 = 13;
/// The image ID word of an image-list entry that stands for the whole hotspot: the entry
/// then has no rectangle.
const WHOLE_HOTSPOT: u16 = 0xFFFF;
/// Words of an image-list entry: the image, then a rectangle unless its left edge is
/// [`WHOLE_HOTSPOT`].
const IMAGE_ENTRY_WORDS: usize = 5;
/// Position of the mouse-down handler among the ten fixed words of a control; drag and
/// mouse up follow.
const CONTROL_HANDLERS_AT: usize = 7;

/// Every handler call of one stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandlerIndex {
    /// The stack's name.
    pub stack: String,
    /// The calls of each handler, by number, in card order and, within a card, hotspot by
    /// hotspot, then `INIT`, then `EXIT`.
    pub calls: BTreeMap<u16, Vec<Call>>,
}

/// One place that calls a handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The card the place belongs to.
    pub card: u16,
    /// Where on the card.
    pub place: CallPlace,
}

/// Where on a card a handler is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallPlace {
    /// An entry of a script.
    Script {
        /// Which script.
        script: ScriptPlace,
        /// The entry's position in the script, from 0.
        entry: usize,
        /// The target word of an `INIT` or `EXIT` entry.
        target: Option<u16>,
        /// The entry's variable word.
        var: u16,
        /// The entry's arguments.
        args: Vec<u16>,
    },
    /// One of the three handler words of a draggable control (kinds 10–12).
    Control {
        /// The hotspot's index.
        hotspot: u16,
        /// Which of the three.
        role: ControlRole,
    },
    /// One of the two handler words of a hover area (kind 13).
    Hover {
        /// The hotspot's index.
        hotspot: u16,
        /// Which of the two.
        role: HoverRole,
    },
}

/// When a draggable control calls a handler (*likely*).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ControlRole {
    /// The button is pressed on the control.
    Down,
    /// The pointer moves while the button is held.
    Drag,
    /// The button is released.
    Up,
}

/// When a hover area calls a handler (*likely*).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HoverRole {
    /// The pointer enters the area.
    Enter,
    /// The pointer leaves it.
    Leave,
}

impl ControlRole {
    const ALL: [Self; 3] = [Self::Down, Self::Drag, Self::Up];

    fn name(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Drag => "drag",
            Self::Up => "up",
        }
    }
}

impl HoverRole {
    const ALL: [Self; 2] = [Self::Enter, Self::Leave];

    fn name(self) -> &'static str {
        match self {
            Self::Enter => "enter",
            Self::Leave => "leave",
        }
    }
}

impl HandlerIndex {
    /// Indexes every handler call in the stack's hotspots and card scripts. Hotspots
    /// whose payload does not decode, and controls too short to hold their handler
    /// words, are skipped.
    pub fn build(stack: &Stack) -> Self {
        let mut index = Self {
            stack: stack.name.clone(),
            calls: BTreeMap::new(),
        };
        for card in stack.cards.values() {
            for hotspot in &card.hotspots {
                let Ok(action) = &hotspot.action else {
                    continue;
                };
                index.add_hotspot(card.id, hotspot.index(), hotspot.record.kind, action);
            }
            for (script, body) in [
                (ScriptPlace::Init, &card.init),
                (ScriptPlace::Exit, &card.exit),
            ] {
                if let Some(body) = body {
                    index.add_script(card.id, script, &body.entries);
                }
            }
        }
        index
    }

    fn add(&mut self, handler: u16, card: u16, place: CallPlace) {
        self.calls
            .entry(handler)
            .or_default()
            .push(Call { card, place });
    }

    fn add_hotspot(&mut self, card: u16, hotspot: u16, kind: u16, action: &Action) {
        match action {
            Action::Script(script) | Action::Movie { script, .. } => {
                let place = ScriptPlace::Hotspot {
                    hotspot,
                    branch: None,
                };
                self.add_script(card, place, &script.entries);
            }
            Action::Switch { branches, rest, .. } => {
                for (branch, action) in branches.iter().enumerate() {
                    for script in action.scripts() {
                        let place = ScriptPlace::Hotspot {
                            hotspot,
                            branch: Some(branch),
                        };
                        self.add_script(card, place, &script.entries);
                    }
                }
                if CONTROL_KINDS.contains(&kind)
                    && let Some(words) = control_handlers(rest)
                {
                    for (role, handler) in ControlRole::ALL.into_iter().zip(words) {
                        if handler != 0 {
                            self.add(handler, card, CallPlace::Control { hotspot, role });
                        }
                    }
                }
            }
            Action::Words(words) if kind == HOVER_KIND => {
                for (role, &handler) in HoverRole::ALL.into_iter().zip(words) {
                    if handler != 0 {
                        self.add(handler, card, CallPlace::Hover { hotspot, role });
                    }
                }
            }
            Action::None | Action::Words(_) => {}
        }
    }

    fn add_script(&mut self, card: u16, script: ScriptPlace, entries: &[ld_mohawk::ScriptEntry]) {
        for (entry, e) in entries.iter().enumerate() {
            if let Opcode::Handler(handler) = e.opcode {
                let place = CallPlace::Script {
                    script,
                    entry,
                    target: e.target,
                    var: e.var,
                    args: e.args.clone(),
                };
                self.add(handler, card, place);
            }
        }
    }

    /// The number of calls of every handler.
    pub fn len(&self) -> usize {
        self.calls.values().map(Vec::len).sum()
    }

    /// Whether no handler is called.
    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }

    /// The index as JSON: the stack, the counts and every handler with its calls.
    pub fn to_json(&self) -> Json {
        let count = |n: usize| Json::UInt(n as u64);
        let handlers = self
            .calls
            .iter()
            .map(|(&handler, calls)| {
                Json::object()
                    .with("handler", u32::from(handler))
                    .with("calls", Json::Array(calls.iter().map(call_json).collect()))
            })
            .collect();
        Json::object()
            .with("stack", self.stack.as_str())
            .with(
                "counts",
                Json::object()
                    .with("handlers", count(self.calls.len()))
                    .with("calls", count(self.len())),
            )
            .with("handlers", Json::Array(handlers))
    }
}

/// The mouse-down, drag and mouse-up handler words of a draggable control, from the
/// words after its switch branches: an image list (a variable, a count and the entries),
/// then ten fixed words of which these are the last three.
pub(crate) fn control_handlers(rest: &[u16]) -> Option<[u16; 3]> {
    let words = control_words(rest)?;
    words
        .get(CONTROL_HANDLERS_AT..CONTROL_HANDLERS_AT + 3)?
        .try_into()
        .ok()
}

/// The words of a draggable control after its image list, from the words after its
/// switch branches: the directions it moves in, its horizontal and vertical ranges
/// (least and most), its steps across and down, its three handlers, and the rest.
pub(crate) fn control_words(rest: &[u16]) -> Option<&[u16]> {
    let count = *rest.get(1)?;
    let mut at = 2;
    for _ in 0..count {
        at += match rest.get(at + 1)? {
            &WHOLE_HOTSPOT => 2,
            _ => IMAGE_ENTRY_WORDS,
        };
    }
    rest.get(at..)
}

fn call_json(call: &Call) -> Json {
    let json = Json::object().with("card", u32::from(call.card));
    match &call.place {
        CallPlace::Script {
            script,
            entry,
            target,
            var,
            args,
        } => {
            let json = json
                .with("entry", Json::UInt(*entry as u64))
                .with("target", target.map(u32::from))
                .with("var", u32::from(*var))
                .with(
                    "args",
                    Json::Array(args.iter().map(|&a| u32::from(a).into()).collect()),
                );
            match script {
                ScriptPlace::Hotspot { hotspot, branch } => json
                    .with("place", "hotspot-script")
                    .with("hotspot", u32::from(*hotspot))
                    .with("branch", branch.map(|b| Json::UInt(b as u64))),
                ScriptPlace::Init => json.with("place", "init"),
                ScriptPlace::Exit => json.with("place", "exit"),
            }
        }
        CallPlace::Control { hotspot, role } => json
            .with("place", "control")
            .with("hotspot", u32::from(*hotspot))
            .with("role", role.name()),
        CallPlace::Hover { hotspot, role } => json
            .with("place", "hover")
            .with("hotspot", u32::from(*hotspot))
            .with("role", role.name()),
    }
}
