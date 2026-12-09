//! The navigation graph of a stack: which card clicking each hotspot leads to, with
//! every variable taken as 0. `docs/navigation.md` describes the rules.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ld_mohawk::{Action, CardTarget, Cursor, CursorChoice, Opcode, ScriptEntry, Transition};

use crate::{Card, Error, Hotspot, Stack};

/// The switch variable that stands for no variable (*guess*); such switches have at most
/// one branch.
pub(crate) const NO_VARIABLE: u16 = 0xFFFF;
/// Hotspot kinds whose records describe draggable controls (10–12) or a pair of handler
/// numbers (13): what they do lives in the engine's handlers.
pub(crate) const HANDLER_KINDS: [u16; 4] = [10, 11, 12, 13];

/// The start card of each stack whose start is known, by stack name.
///
/// Myst Island: the intro hands over to the island through an age-specific handler, so
/// the archive does not say where play starts. 4134 was found by looking at the decoded
/// card images: it is the view along the dock towards the island that the game opens
/// on.
///
/// The other ages: the card a link to the age arrives on, in the engine's table of
/// ages and start cards that a link's first argument picks (`docs/handlers.md`, the
/// shared state; [`LINKS`](crate::links::LINKS)).
const START_CARDS: [(&str, u16); 6] = [
    ("myst", 4134),
    ("stone", 2029),
    ("mechan", 6122),
    ("selen", 1282),
    ("channel", 3137),
    ("dunny", 5038),
];

/// Age handlers, by stack name and number, that change no state the walkthrough reads,
/// so that a hotspot calling one is not an `Action` for that alone. Only handlers called
/// from hotspot scripts matter here; `docs/handlers.md` describes each one.
///
/// Myst Island 198: run by every hotspot that leaves the dock card 4143 before it goes
/// on. If the small vault under the dock's marker switch is open, it turns that switch
/// back on and shuts the vault. The vault opens only when the seven other marker
/// switches are on, which a walk with every variable at 0 never has, so the handler does
/// nothing there. `docs/navigation.md` gives the evidence.
///
/// The others play a movie or a sound, or draw, and change no state at all (*likely*):
/// Myst Island 104 and 119 (the fireplace's turning movie and the library elevator's);
/// Channelwood
/// 100, 101 and 109 (bridges and the stair door), 119 (a hologram), 123 (releases the
/// lever), 127 (an elevator ride) and 129 (the sound of a dry lever); Mechanical 104,
/// 105, 121, 123 and 125 (the snake box, the staircases and the elevator); Selenitic
/// 101 (the maze runner's hint sound again); Stoneship 100 (draws the pump buttons),
/// 102, 103, 111, 112, 117, 119 and 120 (the book, drawers, hologram, valve, trapdoor
/// and side doors).
const NO_STATE_HANDLERS: [(&str, u16); 24] = [
    ("myst", 104),
    ("myst", 119),
    ("myst", 198),
    ("channel", 100),
    ("channel", 101),
    ("channel", 109),
    ("channel", 119),
    ("channel", 123),
    ("channel", 127),
    ("channel", 129),
    ("mechan", 104),
    ("mechan", 105),
    ("mechan", 121),
    ("mechan", 123),
    ("mechan", 125),
    ("selen", 101),
    ("stone", 100),
    ("stone", 102),
    ("stone", 103),
    ("stone", 111),
    ("stone", 112),
    ("stone", 117),
    ("stone", 119),
    ("stone", 120),
];

/// The card play starts on in the stack, if known.
pub fn start_card(stack: &str) -> Option<u16> {
    START_CARDS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(stack))
        .map(|(_, card)| *card)
}

/// What clicking a hotspot does, as far as navigation is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HotspotClass {
    /// Goes to a card, whatever the variables, and changes no game state.
    Navigation,
    /// Which card it goes to (or whether it goes to one) depends on a variable. The
    /// edge, if any, is the one taken when every variable is 0.
    Conditional,
    /// Changes game state: sets variables, turns hotspots on or off, calls an
    /// age-specific handler or links to another age.
    Action,
    /// None of the above: does nothing that is understood, or does not decode.
    Unknown,
}

impl HotspotClass {
    /// Every class, in order.
    pub const ALL: [Self; 4] = [
        Self::Navigation,
        Self::Conditional,
        Self::Action,
        Self::Unknown,
    ];

    /// A lower-case name, for output.
    pub fn name(self) -> &'static str {
        match self {
            Self::Navigation => "navigation",
            Self::Conditional => "conditional",
            Self::Action => "action",
            Self::Unknown => "unknown",
        }
    }
}

/// A classified hotspot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavHotspot {
    /// The card it is on.
    pub card: u16,
    /// Its position in the card's `RLST`.
    pub index: u16,
    /// Its record kind.
    pub kind: u16,
    /// Its cursor, when every variable is 0; `None` when the `HINT` has no entry.
    pub cursor: Option<Cursor>,
    /// Its class.
    pub class: HotspotClass,
}

/// "Clicking hotspot `hotspot` of card `from` goes to card `to`."
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    /// The card the hotspot is on.
    pub from: u16,
    /// The hotspot's position in the card's `RLST`.
    pub hotspot: u16,
    /// The hotspot's cursor, when every variable is 0.
    pub cursor: Option<Cursor>,
    /// The card it goes to.
    pub to: u16,
    /// Whether the target depends on a variable; the edge is the one taken when every
    /// variable is 0.
    pub conditional: bool,
    /// How the change is shown, if the script says.
    pub transition: Option<Transition>,
}

/// The navigation graph of a stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavGraph {
    /// The stack's name.
    pub stack: String,
    /// The card play starts on.
    pub start: u16,
    /// Every card of the stack.
    pub cards: BTreeSet<u16>,
    /// Every hotspot of every card, by card, then in `RLST` order.
    pub hotspots: Vec<NavHotspot>,
    /// One edge per [`HotspotClass::Navigation`] hotspot and per
    /// [`HotspotClass::Conditional`] hotspot that goes to a card when every variable is
    /// 0, in hotspot order.
    pub edges: Vec<Edge>,
    /// The cards reachable from the start card along the edges, the start included.
    pub reachable: BTreeSet<u16>,
}

impl NavGraph {
    /// Builds the graph of the stack, starting from the card `start`.
    pub fn build(stack: &Stack, start: u16) -> Result<Self, Error> {
        if !stack.cards.contains_key(&start) {
            return Err(Error::StartCard(start));
        }
        let zoom_sources = zoom_sources(stack);
        let mut hotspots = Vec::new();
        let mut edges = Vec::new();
        for card in stack.cards.values() {
            for hotspot in &card.hotspots {
                let cursor = hotspot.cursor.as_ref().and_then(default_cursor);
                let (class, target) = classify(stack, card, hotspot, &zoom_sources);
                hotspots.push(NavHotspot {
                    card: card.id,
                    index: hotspot.index(),
                    kind: hotspot.record.kind,
                    cursor,
                    class,
                });
                if let Some(target) = target {
                    edges.push(Edge {
                        from: card.id,
                        hotspot: hotspot.index(),
                        cursor,
                        to: target.card,
                        conditional: class == HotspotClass::Conditional,
                        transition: target.transition,
                    });
                }
            }
        }
        let reachable = reachable(start, &edges);
        Ok(Self {
            stack: stack.name.clone(),
            start,
            cards: stack.cards.keys().copied().collect(),
            hotspots,
            edges,
            reachable,
        })
    }

    /// The cards not reachable from the start card, in order.
    pub fn unreachable(&self) -> Vec<u16> {
        self.cards.difference(&self.reachable).copied().collect()
    }

    /// The number of hotspots in each class; every class is present.
    pub fn class_counts(&self) -> BTreeMap<HotspotClass, usize> {
        let mut counts: BTreeMap<_, _> = HotspotClass::ALL.iter().map(|&c| (c, 0)).collect();
        for hotspot in &self.hotspots {
            *counts.entry(hotspot.class).or_default() += 1;
        }
        counts
    }
}

/// The cursor shown when every variable is 0.
pub(crate) fn default_cursor(choice: &CursorChoice) -> Option<Cursor> {
    match choice {
        CursorChoice::Fixed(cursor) => Some(*cursor),
        CursorChoice::Conditional { cursors, .. } => cursors.first().copied(),
    }
}

/// For each card that a zoom-in entry ([`Opcode::ZoomIn`]) of any hotspot goes to, the
/// cards with such an entry: where a zoom-out from it can return to.
pub(crate) fn zoom_sources(stack: &Stack) -> BTreeMap<u16, BTreeSet<u16>> {
    let mut sources: BTreeMap<u16, BTreeSet<u16>> = BTreeMap::new();
    for card in stack.cards.values() {
        for hotspot in &card.hotspots {
            let Ok(action) = &hotspot.action else {
                continue;
            };
            for script in action.scripts() {
                for entry in &script.entries {
                    if entry.opcode == Opcode::ZoomIn
                        && let Some(CardTarget::Card(to)) = entry.card_change().map(|c| c.target)
                    {
                        sources.entry(to).or_default().insert(card.id);
                    }
                }
            }
        }
    }
    sources
}

/// Where a hotspot leads when every variable is 0.
#[derive(Clone, Copy, Debug)]
struct Target {
    card: u16,
    transition: Option<Transition>,
}

/// Whether the entry changes game state, in the stack `stack`.
pub(crate) fn changes_state(stack: &str, entry: &ScriptEntry) -> bool {
    if let Opcode::Handler(n) = entry.opcode
        && NO_STATE_HANDLERS.contains(&(stack, n))
    {
        return false;
    }
    matches!(
        entry.opcode,
        Opcode::ToggleVariable
            | Opcode::SetVariable
            | Opcode::TakePage
            | Opcode::EnableHotspots
            | Opcode::DisableHotspots
            | Opcode::ToggleHotspots
            | Opcode::ChangeStack
            | Opcode::Handler(_)
    )
}

/// The first card change of the entries.
pub(crate) fn first_change(entries: &[ScriptEntry]) -> Option<ld_mohawk::CardChange> {
    entries.iter().find_map(ScriptEntry::card_change)
}

/// The entries of an action that is a script or a movie, empty for anything else.
pub(crate) fn entries(action: &Action) -> &[ScriptEntry] {
    match action {
        Action::Script(script) | Action::Movie { script, .. } => &script.entries,
        _ => &[],
    }
}

fn classify(
    stack: &Stack,
    card: &Card,
    hotspot: &Hotspot,
    zoom_sources: &BTreeMap<u16, BTreeSet<u16>>,
) -> (HotspotClass, Option<Target>) {
    let record = &hotspot.record;
    let Ok(action) = &hotspot.action else {
        return (HotspotClass::Unknown, None);
    };
    if HANDLER_KINDS.contains(&record.kind) {
        return (HotspotClass::Action, None);
    }
    // The entries run when every variable is 0, and whether the card they lead to
    // depends on a variable.
    let (default, mut conditional) = match action {
        Action::None => {
            return match record.go_to_card() {
                Some(to) if stack.cards.contains_key(&to) => (
                    HotspotClass::Navigation,
                    Some(Target {
                        card: to,
                        transition: None,
                    }),
                ),
                _ => (HotspotClass::Unknown, None),
            };
        }
        Action::Script(_) | Action::Movie { .. } => (entries(action), false),
        Action::Switch {
            variable, branches, ..
        } => {
            let Some(first) = branches.first() else {
                return (HotspotClass::Unknown, None);
            };
            let changes: BTreeSet<_> = branches
                .iter()
                .map(|b| first_change(entries(b)).map(|c| c.target))
                .collect();
            (
                entries(first),
                *variable != NO_VARIABLE && changes.len() > 1,
            )
        }
        Action::Words(_) => return (HotspotClass::Action, None),
    };
    if default.iter().any(|e| changes_state(&stack.name, e)) {
        return (HotspotClass::Action, None);
    }
    let target = first_change(default).and_then(|change| {
        let to = match change.target {
            CardTarget::Destination => record.destination,
            CardTarget::Card(to) => to,
            // With the variable at 0 the record's destination is taken (*guess*).
            CardTarget::DestinationOr { .. } => {
                conditional = true;
                record.destination
            }
            CardTarget::Remembered => {
                let sources = zoom_sources.get(&card.id)?;
                conditional |= sources.len() > 1;
                *sources.first()?
            }
        };
        stack.cards.contains_key(&to).then_some(Target {
            card: to,
            transition: change.transition,
        })
    });
    let class = match (target.is_some(), conditional) {
        (_, true) => HotspotClass::Conditional,
        (true, false) => HotspotClass::Navigation,
        (false, false) => HotspotClass::Unknown,
    };
    (class, target)
}

/// The cards reachable from `start` along the edges.
fn reachable(start: u16, edges: &[Edge]) -> BTreeSet<u16> {
    let mut next: BTreeMap<u16, BTreeSet<u16>> = BTreeMap::new();
    for edge in edges {
        next.entry(edge.from).or_default().insert(edge.to);
    }
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(card) = queue.pop_front() {
        for &to in next.get(&card).into_iter().flatten() {
            if seen.insert(to) {
                queue.push_back(to);
            }
        }
    }
    seen
}
