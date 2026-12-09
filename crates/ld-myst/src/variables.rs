//! The variable index: every place a stack's data names a game variable, whether that
//! place reads or writes it, and with which values. `docs/variables.md` describes the
//! places and the rules.
//!
//! The index holds only what the data says. Age handlers (opcodes 100 and up) may read
//! and write variables that their entries do not name; those are not seen here.

use std::collections::{BTreeMap, BTreeSet};

use ld_cache::Json;
use ld_mohawk::{Action, CardImage, CardResource, CardSound, CursorChoice, Opcode, Script};

use crate::{Card, Stack};

/// The switch and image-list variable that stands for no variable (*guess*).
const NO_VARIABLE: u16 = 0xFFFF;
/// Hotspot kinds whose switch is followed by an image list on a variable.
const IMAGE_SWITCH_KINDS: [u16; 4] = [8, 10, 11, 12];
/// The number of branches of the entries that go to one of two cards by a variable.
const CHOICES: usize = 2;

/// Every use of every variable named in one stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariableIndex {
    /// The stack's name.
    pub stack: String,
    /// The uses of each variable, in card order and, within a card, in the order of
    /// [`Place`]'s variants, hotspot by hotspot.
    pub uses: BTreeMap<u16, Vec<Use>>,
}

/// One place that names a variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    /// The card the place belongs to.
    pub card: u16,
    /// Where on the card.
    pub place: Place,
    /// What the place does with the variable.
    pub access: Access,
}

/// Where on a card a variable is named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// The card's image, picked by the variable (image mode 1).
    Image,
    /// The card's sound, picked by the variable (the `0xFFFC` block).
    Sound,
    /// An entry of the card's resource list (kind 3), by position from 0.
    Resource {
        /// The entry's position.
        entry: usize,
    },
    /// The cursor of a hotspot, picked by the variable (a conditional `HINT` entry).
    Cursor {
        /// The hotspot's index.
        hotspot: u16,
    },
    /// The switch of a hotspot (kinds 7, 8 and 10–12): the variable picks the branch.
    Switch {
        /// The hotspot's index.
        hotspot: u16,
    },
    /// The image list of an image switch (kinds 8 and 10–12): the variable picks the
    /// image.
    SwitchImages {
        /// The hotspot's index.
        hotspot: u16,
    },
    /// An entry of a script.
    Script {
        /// Which script.
        script: ScriptPlace,
        /// The entry's position in the script, from 0.
        entry: usize,
        /// The entry's opcode.
        opcode: Opcode,
    },
}

/// Which script of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptPlace {
    /// The script of a hotspot, or of one branch of its switch.
    Hotspot {
        /// The hotspot's index.
        hotspot: u16,
        /// The branch, from 0, if the hotspot is a switch.
        branch: Option<usize>,
    },
    /// The card's `INIT` script.
    Init,
    /// The card's `EXIT` script.
    Exit,
}

/// What a place does with a variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// The value picks one of `branches` things: images, sounds, IDs, cursors,
    /// branches or cards. The values used are 0 to `branches` − 1, except that a single
    /// branch or image is taken for any value but 0 (`docs/variables.md`).
    Read {
        /// How many there are to pick from.
        branches: usize,
    },
    /// `SetVariable`: the variable is set to the value, `None` if the entry has no
    /// argument.
    Set {
        /// The value.
        value: Option<u16>,
    },
    /// `ToggleVariable`: the engine steps the variable, for most a flip between 0 and
    /// 1; some variables count through more values or only clear (`docs/variables.md`).
    Toggle,
    /// An entry whose opcode is not understood well enough to say: `TakePage`, opcode
    /// 15, age handlers and any other opcode with a non-zero variable word.
    Other,
}

impl Access {
    /// Whether the access reads the variable.
    pub fn is_read(self) -> bool {
        matches!(self, Self::Read { .. })
    }

    /// Whether the access writes the variable.
    pub fn is_write(self) -> bool {
        matches!(self, Self::Set { .. } | Self::Toggle)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Read { .. } => "read",
            Self::Set { .. } => "set",
            Self::Toggle => "toggle",
            Self::Other => "other",
        }
    }
}

/// What the uses of one variable add up to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// The number of uses that read it.
    pub reads: usize,
    /// The number of uses that write it.
    pub writes: usize,
    /// The number of uses whose access is [`Access::Other`].
    pub other: usize,
    /// The most branches any read picks from, 0 if none reads it.
    pub branches: usize,
    /// Every value written: the arguments of `SetVariable`, and 0 and 1 if it is
    /// toggled.
    pub values: BTreeSet<u16>,
}

/// Opcodes whose variable word always names a variable, even when it is 0. For the
/// others a variable word of 0 is taken as no variable.
fn names_variable(opcode: Opcode) -> bool {
    matches!(
        opcode,
        Opcode::ToggleVariable
            | Opcode::SetVariable
            | Opcode::ChooseCard
            | Opcode::ChooseCardRight
            | Opcode::ChooseCardLeft
            | Opcode::TakePage
            | Opcode::PlaySoundForVariable
            | Opcode::Unknown(15)
    )
}

impl VariableIndex {
    /// Indexes every use of a variable in the stack's cards, hotspots, cursors and
    /// scripts. Hotspots whose payload does not decode are skipped.
    pub fn build(stack: &Stack) -> Self {
        let mut index = Self {
            stack: stack.name.clone(),
            uses: BTreeMap::new(),
        };
        for card in stack.cards.values() {
            index.add_card(card);
        }
        index
    }

    fn add(&mut self, variable: u16, card: u16, place: Place, access: Access) {
        self.uses.entry(variable).or_default().push(Use {
            card,
            place,
            access,
        });
    }

    fn add_card(&mut self, card: &Card) {
        let id = card.id;
        if let CardImage::Conditional { variable, images } = &card.view.image {
            let access = Access::Read {
                branches: images.len(),
            };
            self.add(*variable, id, Place::Image, access);
        }
        if let CardSound::Conditional { variable, actions } = &card.view.sound {
            let access = Access::Read {
                branches: actions.len(),
            };
            self.add(*variable, id, Place::Sound, access);
        }
        for (entry, resource) in card.view.resources.iter().enumerate() {
            if let CardResource::Conditional { variable, ids, .. } = resource {
                let access = Access::Read {
                    branches: ids.len(),
                };
                self.add(*variable, id, Place::Resource { entry }, access);
            }
        }
        for hotspot in &card.hotspots {
            let index = hotspot.index();
            if let Some(CursorChoice::Conditional { variable, cursors }) = &hotspot.cursor {
                let access = Access::Read {
                    branches: cursors.len(),
                };
                self.add(*variable, id, Place::Cursor { hotspot: index }, access);
            }
            let Ok(action) = &hotspot.action else {
                continue;
            };
            match action {
                Action::Script(script) | Action::Movie { script, .. } => {
                    let place = ScriptPlace::Hotspot {
                        hotspot: index,
                        branch: None,
                    };
                    self.add_script(id, place, script);
                }
                Action::Switch {
                    variable,
                    branches,
                    rest,
                } => {
                    if *variable != NO_VARIABLE {
                        let access = Access::Read {
                            branches: branches.len(),
                        };
                        self.add(*variable, id, Place::Switch { hotspot: index }, access);
                    }
                    if IMAGE_SWITCH_KINDS.contains(&hotspot.record.kind)
                        && let [variable, count, ..] = rest[..]
                        && variable != NO_VARIABLE
                    {
                        let access = Access::Read {
                            branches: count.into(),
                        };
                        self.add(variable, id, Place::SwitchImages { hotspot: index }, access);
                    }
                    for (branch, action) in branches.iter().enumerate() {
                        for script in action.scripts() {
                            let place = ScriptPlace::Hotspot {
                                hotspot: index,
                                branch: Some(branch),
                            };
                            self.add_script(id, place, script);
                        }
                    }
                }
                Action::None | Action::Words(_) => {}
            }
        }
        if let Some(script) = &card.init {
            self.add_script(id, ScriptPlace::Init, script);
        }
        if let Some(script) = &card.exit {
            self.add_script(id, ScriptPlace::Exit, script);
        }
    }

    fn add_script(&mut self, card: u16, script: ScriptPlace, body: &Script) {
        for (entry, e) in body.entries.iter().enumerate() {
            if e.var == 0 && !names_variable(e.opcode) {
                continue;
            }
            let access = match e.opcode {
                Opcode::ToggleVariable => Access::Toggle,
                Opcode::SetVariable => Access::Set {
                    value: e.args.first().copied(),
                },
                Opcode::ChooseCard | Opcode::ChooseCardRight | Opcode::ChooseCardLeft => {
                    Access::Read { branches: CHOICES }
                }
                Opcode::PlaySoundForVariable => Access::Read {
                    branches: e.args.len(),
                },
                _ => Access::Other,
            };
            let place = Place::Script {
                script,
                entry,
                opcode: e.opcode,
            };
            self.add(e.var, card, place, access);
        }
    }

    /// What the uses of the variable add up to; the default if it has none.
    pub fn summary(&self, variable: u16) -> Summary {
        let mut summary = Summary::default();
        for u in self.uses.get(&variable).into_iter().flatten() {
            match u.access {
                Access::Read { branches } => {
                    summary.reads += 1;
                    summary.branches = summary.branches.max(branches);
                }
                Access::Set { value } => {
                    summary.writes += 1;
                    summary.values.extend(value);
                }
                Access::Toggle => {
                    summary.writes += 1;
                    summary.values.extend([0, 1]);
                }
                Access::Other => summary.other += 1,
            }
        }
        summary
    }

    /// The number of uses that read a variable.
    pub fn reads(&self) -> usize {
        self.count(Access::is_read)
    }

    /// The number of uses that write a variable.
    pub fn writes(&self) -> usize {
        self.count(Access::is_write)
    }

    /// The number of uses whose access is [`Access::Other`].
    pub fn others(&self) -> usize {
        self.count(|a| a == Access::Other)
    }

    fn count(&self, test: impl Fn(Access) -> bool) -> usize {
        self.uses
            .values()
            .flatten()
            .filter(|u| test(u.access))
            .count()
    }

    /// The variables that some place reads and none writes. *Guess:* they are set by
    /// the engine, through age handlers or entries not understood yet.
    pub fn read_only(&self) -> Vec<u16> {
        self.select(|s| s.reads > 0 && s.writes == 0)
    }

    /// The variables that some place writes and none reads. *Guess:* the engine reads
    /// them.
    pub fn write_only(&self) -> Vec<u16> {
        self.select(|s| s.writes > 0 && s.reads == 0)
    }

    /// The variables named only by uses whose access is [`Access::Other`].
    pub fn other_only(&self) -> Vec<u16> {
        self.select(|s| s.reads == 0 && s.writes == 0)
    }

    fn select(&self, test: impl Fn(&Summary) -> bool) -> Vec<u16> {
        self.uses
            .keys()
            .copied()
            .filter(|&v| test(&self.summary(v)))
            .collect()
    }

    /// The index as JSON: the stack, counts, the read-only, write-only and other-only
    /// lists, and every variable with its summary and uses.
    pub fn to_json(&self) -> Json {
        let count = |n: usize| Json::UInt(n as u64);
        let list =
            |vars: Vec<u16>| Json::Array(vars.into_iter().map(|v| u32::from(v).into()).collect());
        let (read_only, write_only, other_only) =
            (self.read_only(), self.write_only(), self.other_only());
        let counts = Json::object()
            .with("variables", count(self.uses.len()))
            .with("uses", count(self.uses.values().map(Vec::len).sum()))
            .with("reads", count(self.reads()))
            .with("writes", count(self.writes()))
            .with("other", count(self.others()))
            .with("read_only", count(read_only.len()))
            .with("write_only", count(write_only.len()))
            .with("other_only", count(other_only.len()));
        let variables = self
            .uses
            .iter()
            .map(|(&variable, uses)| {
                let s = self.summary(variable);
                Json::object()
                    .with("variable", u32::from(variable))
                    .with("reads", count(s.reads))
                    .with("writes", count(s.writes))
                    .with("other", count(s.other))
                    .with("branches", count(s.branches))
                    .with(
                        "values",
                        Json::Array(s.values.iter().map(|&v| u32::from(v).into()).collect()),
                    )
                    .with("uses", Json::Array(uses.iter().map(use_json).collect()))
            })
            .collect();
        Json::object()
            .with("stack", self.stack.as_str())
            .with("counts", counts)
            .with("read_only", list(read_only))
            .with("write_only", list(write_only))
            .with("other_only", list(other_only))
            .with("variables", Json::Array(variables))
    }
}

fn use_json(u: &Use) -> Json {
    let index = |i: usize| Json::UInt(i as u64);
    let mut json = Json::object()
        .with("card", u32::from(u.card))
        .with("access", u.access.name());
    json = match u.access {
        Access::Read { branches } => json.with("branches", index(branches)),
        Access::Set { value } => json.with("value", value.map(u32::from)),
        Access::Toggle | Access::Other => json,
    };
    match &u.place {
        Place::Image => json.with("place", "image"),
        Place::Sound => json.with("place", "sound"),
        Place::Resource { entry } => json.with("place", "resource").with("entry", index(*entry)),
        Place::Cursor { hotspot } => json
            .with("place", "cursor")
            .with("hotspot", u32::from(*hotspot)),
        Place::Switch { hotspot } => json
            .with("place", "switch")
            .with("hotspot", u32::from(*hotspot)),
        Place::SwitchImages { hotspot } => json
            .with("place", "switch-images")
            .with("hotspot", u32::from(*hotspot)),
        Place::Script {
            script,
            entry,
            opcode,
        } => {
            let json = json
                .with("entry", index(*entry))
                .with("opcode", u32::from(opcode.code()));
            match script {
                ScriptPlace::Hotspot { hotspot, branch } => json
                    .with("place", "hotspot-script")
                    .with("hotspot", u32::from(*hotspot))
                    .with("branch", branch.map(index)),
                ScriptPlace::Init => json.with("place", "init"),
                ScriptPlace::Exit => json.with("place", "exit"),
            }
        }
    }
}
