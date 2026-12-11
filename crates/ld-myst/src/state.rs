//! How the lowering reads game state: which IR variable holds each stored value of the
//! catalogue, and how a read of a catalogue number on a card becomes a condition on
//! those variables. `docs/lowering.md` (Lowering state) describes the rules.

use std::collections::{BTreeMap, BTreeSet};

use ld_ir::{Comparison, Condition, Life as IrLife, SceneId, Variable as IrVariable, VariableId};

use crate::age_pages::{self, Cover};
use crate::atrus;
use crate::catalogue::GLOBAL;
use crate::checkpoints::ARRIVAL_CARDS;
use crate::courtyard::{self, OPEN as COURTYARD_BOXES};
use crate::elevator::{self, ROTATION};
use crate::fireplace;
use crate::fortress::{self, DIRECTION};
use crate::generator::{self, DOWN, TRIPPED, VOLTAGE};
use crate::imager::{self, ERASED, ON, SELECTION};
use crate::maze::{self, POSITION};
use crate::observatory::{self, CENTURY, DAY, HOUR, LIGHTS, MINUTE, MONTH, VIEW, YEARS};
use crate::power;
use crate::pump;
use crate::receiver;
use crate::tower::{self, GEARS_OPEN, SHIP_AFLOAT, TOWER, TOWER_VALUES};
use crate::variants::{FIXED, SCRATCH, TRANSIENT, scratch_range};
use crate::water;
use crate::{Card, Kind, Life, Stack, VariableIndex, catalogue, lookup};

/// The IR variable of catalogue number `number` of the archive `stack`, for every
/// stored value but the card scratch value: the number itself for state shared by
/// every age and for Myst Island's own, and for another age's own the number plus the
/// age's place in [`ARRIVAL_CARDS`] times 65,536, so that the ages' variables stay
/// apart on a disc that holds them all. Card IDs start at 1,000, so the card scratch
/// values (card × 65,536 + 105) never meet these.
pub(crate) fn variable_id(stack: &str, number: u16) -> VariableId {
    let own = catalogue(stack).is_some_and(|t| t.iter().any(|v| v.number == number));
    let shared = !own && GLOBAL.iter().any(|v| v.number == number);
    let age = ARRIVAL_CARDS
        .iter()
        .position(|(name, ..)| *name == stack)
        .filter(|_| !shared)
        .unwrap_or(0);
    VariableId((age as u32) << 16 | u32::from(number))
}

/// The value of the ending (var 106) once Atrus has come back and the books are gone.
pub(crate) const BOOKS_GONE: u16 = 4;
/// The ending.
pub(crate) const ENDING: u16 = 106;
/// The page held: 0 none, 1 to 6 the blue pages and 7 to 12 the red ones (library,
/// Selenitic, Mechanical, Stoneship, Channelwood, fireplace), 13 the white page.
pub(crate) const HELD_PAGE: u16 = 1000;
/// The white page, as held.
pub(crate) const WHITE_PAGE: u16 = 13;
/// The red and blue books' pages, one bit per page.
pub(crate) const RED_PAGES: u16 = 1001;
pub(crate) const BLUE_PAGES: u16 = 1002;

/// Stored state that the disc keeps in fewer values than the game, because a redesign
/// for the remote keeps only the values that matter, by archive and number: the range
/// the disc gives it.
const REDESIGNED: &[(&str, u16, u16)] = &[
    // The tower: no position or one of the four, instead of an angle in degrees.
    ("myst", TOWER, TOWER_VALUES),
    // The imager's erase: whether the first press has been made, instead of the step
    // of a ticking sequence.
    ("myst", imager::ARMED, imager::ARMED_VALUES),
    // The receiver's angles: a stop of each source's few, instead of tenths of a degree.
    ("selen", receiver::ANGLES[0], receiver::STOPS),
    ("selen", receiver::ANGLES[1], receiver::STOPS),
    ("selen", receiver::ANGLES[2], receiver::STOPS),
    ("selen", receiver::ANGLES[3], receiver::STOPS),
    ("selen", receiver::ANGLES[4], receiver::STOPS),
];

/// The number of values the disc keeps for a stored catalogue number.
fn stored_values(stack: &str, number: u16, catalogued: u16) -> u16 {
    REDESIGNED
        .iter()
        .find(|r| r.0 == stack && r.1 == number)
        .map_or(catalogued, |r| r.2)
}

/// How the engine computes a computed variable from stored state, for those the
/// lowering can express. The others are read at their initial value.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Formula {
    /// A function of a few stored values, small enough to try every combination. A
    /// formula that reads a card's scratch value has the `card` it is read on.
    Table {
        sources: &'static [u16],
        eval: fn(&[u16]) -> u16,
        card: Option<u16>,
    },
    /// 1 while a page is in its place: the books are not gone, the page is not in its
    /// book (`mask` of `book`) and not held (`page`). A place that something hides
    /// reads the two together, by its `cover`.
    PagePresent {
        book: u16,
        mask: u16,
        page: u16,
        cover: Option<Cover>,
    },
    /// 1 while a bit (`mask`) of a stored value that holds a set of flags is set.
    Bit { source: u16, mask: u16 },
    /// 1 while each of several stored values (`sources`) holds its value of `values`:
    /// a test of a few large values together, too many to try every combination.
    Equals {
        sources: &'static [u16],
        values: &'static [u16],
    },
    /// A courtyard box: 1 shut or 2 open, by the box's bit of the boxes open. The game
    /// reads 0 while the box is not shown (the card's scratch value 0, until the
    /// pointer is over it); the disc always shows it.
    CourtyardBox { mask: u16 },
}

/// The formulas, by archive and number. Page numbers of the held page: 1 to 6 the blue
/// pages and 7 to 12 the red ones, library first; bit 0 of a book is the library page
/// and bit 5 the fireplace page.
fn formula(stack: &str, number: u16) -> Option<Formula> {
    let table = |sources, eval| {
        Some(Formula::Table {
            sources,
            eval,
            card: None,
        })
    };
    match (stack, number) {
        // The library's stair picture: the bookcase open or shut, before and after the
        // books are gone.
        ("myst", 1) => table(&[0, ENDING], |s| match (s[1] == BOOKS_GONE, s[0] == 1) {
            (false, shut) => u16::from(!shut),
            (true, true) => 2,
            (true, false) => 3,
        }),
        // The fireplace grid: the pattern right, and each button pressed.
        ("myst", fireplace::PATTERN_RIGHT) => Some(Formula::Equals {
            sources: &fireplace::ROWS,
            values: &fireplace::PATTERN,
        }),
        ("myst", n) if let Some((source, mask)) = fireplace::bit_of(n) => {
            Some(Formula::Bit { source, mask })
        }
        ("myst", 24) => Some(Formula::PagePresent {
            book: BLUE_PAGES,
            mask: 1 << 5,
            page: 6,
            cover: None,
        }),
        ("myst", 25) => Some(Formula::PagePresent {
            book: RED_PAGES,
            mask: 1 << 5,
            page: 12,
            cover: None,
        }),
        ("myst", n @ courtyard::FIRST_BOX..=courtyard::LAST_BOX) => Some(Formula::CourtyardBox {
            mask: courtyard::bit(n),
        }),
        // The clock tower's control wheels: the hour and the minute step, each modulo 3.
        ("myst", 37) => table(&[1111, 1112], |s| 3 * (s[1] % 3) + s[0] % 3),
        // The clock tower's time: hour and five-minute step.
        ("myst", 43) => table(&[1111, 1112], |s| s[0] * 12 + s[1]),
        // The dock switch against the ship: on with the ship sunk, off with it afloat.
        ("myst", 48) => table(&[4, 10], |s| match (s[0] != 0, s[1] != 0) {
            (true, false) => 1,
            (false, true) => 2,
            _ => 0,
        }),
        // The tower: at a position, the key plaque, the window and the ladder-top views.
        ("myst", 13) => table(&[TOWER], tower::at_position),
        ("myst", 14) => table(&[TOWER], tower::key_plaque),
        ("myst", 15) => table(&[TOWER, GEARS_OPEN, SHIP_AFLOAT], tower::window_view),
        ("myst", 16) => table(&[TOWER], tower::ladder_view),
        // The imager: what the dock's cards show over it, the digits' images, whether
        // it shows the water, and its picture.
        ("myst", 34) => table(&[SELECTION, ON, ERASED], imager::shown),
        ("myst", 35) => table(&[SELECTION], imager::left_digit),
        ("myst", 36) => table(&[SELECTION], imager::right_digit),
        ("myst", 45) => table(&[SELECTION, ON, ERASED], imager::showing_water),
        ("myst", 51) => table(&[SELECTION, ERASED], imager::picture_var),
        // The generator: the rocket's power, the generator running, its buttons, the
        // voltage's dial and the rocket's, and the breakers.
        ("myst", 44) => table(&[VOLTAGE, TRIPPED], generator::rocket_power),
        ("myst", 49) => table(&[VOLTAGE], generator::running),
        ("myst", n @ 52..=61) => Some(Formula::Bit {
            source: DOWN,
            mask: 1 << (n - 52),
        }),
        ("myst", 62) => table(&[VOLTAGE], generator::tens),
        ("myst", 63) => table(&[VOLTAGE], generator::units),
        ("myst", 64) => table(&[VOLTAGE, TRIPPED], generator::rocket_tens),
        ("myst", 65) => table(&[VOLTAGE, TRIPPED], generator::rocket_units),
        ("myst", 96) => table(&[VOLTAGE], generator::needle),
        ("myst", 97) => table(&[VOLTAGE, TRIPPED], generator::rocket_needle),
        ("myst", 93) => table(&[TRIPPED], |s| u16::from(s[0] == 1)),
        ("myst", 94) => table(&[TRIPPED], |s| u16::from(s[0] == 2)),
        // The way out of the tree, by its position.
        ("myst", 95) => table(&[72], |s| match s[0] {
            0 => 0,
            4 | 5 => 1,
            _ => 2,
        }),
        // The gas valve's picture.
        ("myst", 99) => table(&[1118], |s| s[0] % 6),
        ("myst", 102) => Some(Formula::PagePresent {
            book: RED_PAGES,
            mask: 1,
            page: 7,
            cover: None,
        }),
        ("myst", 103) => Some(Formula::PagePresent {
            book: BLUE_PAGES,
            mask: 1,
            page: 1,
            cover: None,
        }),
        // The observatory: the digits of the setting, and the viewer's picture.
        ("myst", 73) => table(&[MONTH], observatory::month),
        ("myst", 74) => table(&[DAY], observatory::day_tens),
        ("myst", 75) => table(&[DAY], observatory::day_units),
        ("myst", 76) => table(&[CENTURY], observatory::year_thousands),
        ("myst", 77) => table(&[CENTURY], observatory::year_hundreds),
        ("myst", 78) => table(&[CENTURY, YEARS], observatory::year_tens),
        ("myst", 79) => table(&[YEARS], observatory::year_units),
        ("myst", 80) => table(&[HOUR], observatory::hour_tens),
        ("myst", 81) => table(&[HOUR], observatory::hour_units),
        ("myst", 82) => table(&[MINUTE], observatory::minute_tens),
        ("myst", 83) => table(&[MINUTE], observatory::minute_units),
        ("myst", 88) => table(&[HOUR], observatory::afternoon),
        ("myst", observatory::VIEWER) => table(&[LIGHTS, VIEW], observatory::viewer),
        // The boiler lit, and fully pressurised.
        ("myst", 305) => table(&[98, 1118], |s| u16::from(s[0] == 1 && s[1] > 0)),
        ("myst", 307) => table(&[98, 1118], |s| u16::from(s[0] == 1 && s[1] > 12)),
        // Channelwood's spiral stair's upper door: 0 shut, and open 1 (the game reads 2
        // for a moment after its lever opens it, for the same picture and way through).
        ("channel", 33) => table(&[16], |s| s[0].min(1)),
        // Channelwood's water: where it runs, by the valves and the pipe bridge.
        ("channel", n)
            if let Some(&(_, sources, eval)) = water::FORMULAS.iter().find(|f| f.0 == n) =>
        {
            table(sources, eval)
        }
        // Selenitic's receiver: each source's angle's digits, and its arrows' lights.
        ("selen", n) if let Some((_, sources, eval)) = receiver::formula(n) => table(sources, eval),
        // Selenitic's maze runner: the window, the compass and the buttons' lights, from
        // the car's position.
        ("selen", 7) => table(&[POSITION], maze::display),
        ("selen", 25) => table(&[POSITION], maze::heading),
        ("selen", 31) => table(&[POSITION], maze::forward_allowed),
        ("selen", 32) => table(&[POSITION], maze::turns_allowed),
        ("selen", 33) => table(&[POSITION], maze::back_allowed),
        // Stoneship's pump, chest and key: the pump's buttons, the chest floating, the
        // lighthouse's and the key's pictures, and the trapdoor unlockable.
        ("stone", n) if let Some((_, sources, eval)) = pump::formula(n) => table(sources, eval),
        // Stoneship's power and the ship's chamber light: the tunnels' pictures, a
        // brother's room's door, the battery's light and the side doors.
        ("stone", n) if let Some((_, sources, eval)) = power::formula(n) => table(sources, eval),
        // D'ni: Atrus gone from his desk, and the Myst book on it, from the ending.
        ("dunny", n) if let Some((_, sources, eval)) = atrus::formula(n) => table(sources, eval),
        // The ages' pages in their places, and the drawers and the crate that hide some.
        (_, n) if let Some(f) = age_pages::formula(stack, n) => Some(f),
        // Mechanical's elevator door: open at one step of the elevator's rotation.
        ("mechan", 7) => table(&[ROTATION], elevator::door_open),
        // Mechanical's doorways: the big cog shows at one direction of the fortress.
        ("mechan", 6) => table(&[DIRECTION], fortress::cog_shown),
        _ => None,
    }
}

/// A condition that may also be always or never true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Tri {
    /// Never holds.
    Never,
    /// Always holds.
    Always,
    /// Holds when the condition does.
    When(Condition),
}

impl Tri {
    /// Every one of the parts holds.
    pub(crate) fn all(parts: impl IntoIterator<Item = Tri>) -> Tri {
        let mut list = Vec::new();
        for part in parts {
            match part {
                Tri::Never => return Tri::Never,
                Tri::Always => {}
                Tri::When(Condition::And(inner)) => list.extend(inner),
                Tri::When(c) => list.push(c),
            }
        }
        match list.len() {
            0 => Tri::Always,
            1 => Tri::When(list.pop().expect("one condition")),
            _ => Tri::When(Condition::And(list)),
        }
    }

    /// At least one of the parts holds.
    pub(crate) fn any(parts: impl IntoIterator<Item = Tri>) -> Tri {
        let mut list = Vec::new();
        for part in parts {
            match part {
                Tri::Always => return Tri::Always,
                Tri::Never => {}
                Tri::When(Condition::Or(inner)) => list.extend(inner),
                Tri::When(c) => list.push(c),
            }
        }
        match list.len() {
            0 => Tri::Never,
            1 => Tri::When(list.pop().expect("one condition")),
            _ => Tri::When(Condition::Or(list)),
        }
    }

    fn not(self) -> Tri {
        match self {
            Tri::Never => Tri::Always,
            Tri::Always => Tri::Never,
            Tri::When(Condition::Not(c)) => Tri::When(*c),
            Tri::When(c) => Tri::When(Condition::Not(Box::new(c))),
        }
    }
}

/// The condition that holds exactly when the values of a list of dimensions are one of
/// `rows`, each row giving one value per dimension. `domains` gives each dimension's
/// values and `leaf` the condition that a dimension's value is in a set.
///
/// Dimensions are split one by one, values that lead to the same rest are merged, and
/// a dimension whose values all lead to the same rest is left out.
pub(crate) fn factor(
    domains: &[Vec<u16>],
    rows: &BTreeSet<Vec<u16>>,
    leaf: &impl Fn(usize, &BTreeSet<u16>) -> Tri,
) -> Tri {
    let rows: Vec<&[u16]> = rows.iter().map(Vec::as_slice).collect();
    split(domains, &rows, 0, leaf)
}

fn split(
    domains: &[Vec<u16>],
    rows: &[&[u16]],
    depth: usize,
    leaf: &impl Fn(usize, &BTreeSet<u16>) -> Tri,
) -> Tri {
    if rows.is_empty() {
        return Tri::Never;
    }
    let total = domains[depth..]
        .iter()
        .fold(1usize, |n, d| n.saturating_mul(d.len()));
    if depth == domains.len() || rows.len() >= total {
        return Tri::Always;
    }
    let mut by_value: BTreeMap<u16, Vec<&[u16]>> = BTreeMap::new();
    for row in rows {
        by_value.entry(row[0]).or_default().push(&row[1..]);
    }
    let mut merged: Vec<(Tri, BTreeSet<u16>)> = Vec::new();
    for &value in &domains[depth] {
        let rest = by_value.get(&value).map_or(&[][..], Vec::as_slice);
        let sub = split(domains, rest, depth + 1, leaf);
        match merged.iter_mut().find(|(t, _)| *t == sub) {
            Some((_, values)) => {
                values.insert(value);
            }
            None => merged.push((sub, BTreeSet::from([value]))),
        }
    }
    if merged.len() == 1 {
        return merged.pop().expect("one").0;
    }
    Tri::any(
        merged
            .into_iter()
            .filter(|(t, _)| *t != Tri::Never)
            .map(|(t, values)| Tri::all([leaf(depth, &values), t])),
    )
}

/// The condition that a variable of `values` values holds one of `set`.
pub(crate) fn in_set(variable: VariableId, values: u16, set: &BTreeSet<u16>) -> Tri {
    let compare = |op, value| {
        Tri::When(Condition::Compare {
            variable,
            op,
            value,
        })
    };
    let set: BTreeSet<u16> = set.iter().copied().filter(|&v| v < values).collect();
    if set.is_empty() {
        return Tri::Never;
    }
    if set.len() == usize::from(values) {
        return Tri::Always;
    }
    if set.len() == 1 {
        return compare(Comparison::Eq, *set.first().expect("one value"));
    }
    if set.len() + 1 == usize::from(values) {
        let missing = (0..values).find(|v| !set.contains(v)).expect("one missing");
        return compare(Comparison::Ne, missing);
    }
    let (low, high) = (*set.first().expect("values"), *set.last().expect("values"));
    if usize::from(high - low) + 1 == set.len() {
        return match (low == 0, high + 1 == values) {
            (true, _) => compare(Comparison::Le, high),
            (_, true) => compare(Comparison::Ge, low),
            _ => Tri::all([compare(Comparison::Ge, low), compare(Comparison::Le, high)]),
        };
    }
    // Any other set: one comparison per value, or per value outside it if there are
    // fewer of those.
    let outside: BTreeSet<u16> = (0..values).filter(|v| !set.contains(v)).collect();
    if outside.len() < set.len() {
        return in_set(variable, values, &outside).not();
    }
    Tri::any(set.into_iter().map(|v| compare(Comparison::Eq, v)))
}

/// What a read of a catalogue number on a card depends on.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Source {
    /// Nothing the disc keeps: the read always gives this value.
    Fixed(u16),
    /// One stored value.
    Stored(VariableId),
    /// A computed value.
    Computed(Formula),
}

/// A read of a catalogue number on a card.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Read {
    /// The number of values it gives, 0 to `values` − 1.
    pub values: u16,
    /// The value it gives at the start of a new game.
    pub initial: u16,
    /// What it depends on.
    pub source: Source,
}

impl Read {
    /// The values it can give.
    pub(crate) fn domain(&self) -> Vec<u16> {
        match self.source {
            Source::Fixed(value) => vec![value],
            _ => (0..self.values).collect(),
        }
    }
}

/// The same read, wherever it is: the number, and the card for state each card keeps
/// for itself (the scratch value).
pub(crate) type ReadKey = (u16, Option<u16>);

/// A stored value the lowering has made an IR variable for.
#[derive(Clone, Copy, Debug)]
struct Stored {
    number: u16,
    /// The card whose own value it is, for the scratch value.
    card: Option<u16>,
    values: u16,
    initial: u16,
    life: Life,
}

/// The state the lowering reads: the reads it has met and the IR variables they use.
pub(crate) struct StateModel<'a> {
    stack: &'a Stack,
    stored: BTreeMap<VariableId, Stored>,
    /// The cards on which the lowering reads or writes each stored value.
    used_on: BTreeMap<VariableId, BTreeSet<u16>>,
    /// Computed numbers read at their initial value because the lowering cannot yet
    /// express them, with the number of places that read each.
    pub unlowered: BTreeMap<u16, usize>,
}

impl<'a> StateModel<'a> {
    pub(crate) fn new(stack: &'a Stack) -> Self {
        Self {
            stack,
            stored: BTreeMap::new(),
            used_on: BTreeMap::new(),
            unlowered: BTreeMap::new(),
        }
    }

    /// The key of a read of `number` on `card`: the card's own for its scratch value
    /// and for what is computed from it.
    pub(crate) fn key(&self, card: u16, number: u16) -> ReadKey {
        let per_card = number == SCRATCH
            || matches!(
                formula(&self.stack.name, number),
                Some(Formula::Table { sources, .. }) if sources.contains(&SCRATCH)
            );
        (number, per_card.then_some(card))
    }

    /// The IR variable of a stored number, made the first time it is asked for.
    fn stored(&mut self, card: &Card, number: u16) -> Option<VariableId> {
        let entry = lookup(&self.stack.name, number)?;
        let (Kind::Stored(life) | Kind::StoredReadsAs(life, _)) = entry.kind else {
            return None;
        };
        let (id, stored) = if number == SCRATCH {
            let values = scratch_range(card);
            (
                VariableId(u32::from(card.id) << 16 | u32::from(number)),
                Stored {
                    number,
                    card: Some(card.id),
                    values,
                    initial: entry.initial,
                    life,
                },
            )
        } else {
            (
                variable_id(&self.stack.name, number),
                Stored {
                    number,
                    card: None,
                    values: stored_values(&self.stack.name, number, entry.values.max(1)),
                    initial: entry.initial,
                    life,
                },
            )
        };
        self.stored.entry(id).or_insert(stored);
        self.used_on.entry(id).or_default().insert(card.id);
        Some(id)
    }

    /// How a read of `number` on `card` lowers. Counts a computed number it cannot
    /// express in [`StateModel::unlowered`].
    pub(crate) fn read(&mut self, card: &Card, number: u16) -> Read {
        let fixed = |value| Read {
            values: value + 1,
            initial: value,
            source: Source::Fixed(value),
        };
        let stack = self.stack.name.as_str();
        if let Some(&(_, _, value)) = FIXED.iter().find(|r| r.0 == stack && r.1 == number) {
            return fixed(value);
        }
        if TRANSIENT
            .iter()
            .any(|&(s, c, v)| s == stack && (c == 0 || c == card.id) && v == number)
        {
            return fixed(lookup(stack, number).map_or(0, |v| v.initial));
        }
        let Some(entry) = lookup(stack, number) else {
            *self.unlowered.entry(number).or_default() += 1;
            return fixed(0);
        };
        match entry.kind {
            Kind::Constant(value) => fixed(value),
            Kind::Parameter => fixed(0),
            Kind::Stored(_) | Kind::StoredReadsAs(..) => {
                let id = self.stored(card, number).expect("a stored entry");
                Read {
                    values: self.stored[&id].values,
                    initial: entry.initial,
                    source: Source::Stored(id),
                }
            }
            Kind::Computed => match formula(stack, number) {
                Some(mut f) => {
                    if let Formula::Table {
                        sources, card: on, ..
                    } = &mut f
                        && sources.contains(&SCRATCH)
                    {
                        *on = Some(card.id);
                    }
                    let sources: Vec<u16> = match f {
                        Formula::Table { sources, .. } | Formula::Equals { sources, .. } => {
                            sources.to_vec()
                        }
                        Formula::PagePresent { book, cover, .. } => {
                            let mut sources = vec![ENDING, book, HELD_PAGE];
                            sources.extend(cover.map(|c| c.source));
                            sources
                        }
                        Formula::Bit { source, .. } => vec![source],
                        Formula::CourtyardBox { .. } => vec![COURTYARD_BOXES],
                    };
                    for source in sources {
                        self.stored(card, source)
                            .expect("a formula reads stored state");
                    }
                    // A courtyard box is shown from the start, shut, where the game
                    // hides it until the pointer is over it.
                    let initial = match f {
                        Formula::CourtyardBox { .. } => courtyard::SHUT_BOX,
                        _ => entry.initial,
                    };
                    Read {
                        values: entry.values,
                        initial,
                        source: Source::Computed(f),
                    }
                }
                None => {
                    *self.unlowered.entry(number).or_default() += 1;
                    fixed(entry.initial)
                }
            },
        }
    }

    /// The IR variables made for the game's progress, which save codes and the pages
    /// screen read wherever play is, whether or not a card reads them.
    pub(crate) fn progress(&self) -> impl Iterator<Item = VariableId> + '_ {
        self.stored
            .iter()
            .filter(|(_, s)| s.card.is_none() && s.life == Life::Progress)
            .map(|(&id, _)| id)
    }

    /// The IR variable that holds `number` on `card`, if it is stored state.
    pub(crate) fn variable(&mut self, card: &Card, number: u16) -> Option<VariableId> {
        self.stored(card, number)
    }

    /// The page whose presence in its place a read gives, for a read of a page's place,
    /// with the values the read gives while the page is there to be taken and while it
    /// is not but could be put back.
    pub(crate) fn page_of(&self, read: &Read) -> Option<(u16, BTreeSet<u16>, BTreeSet<u16>)> {
        let Source::Computed(Formula::PagePresent { page, cover, .. }) = read.source else {
            return None;
        };
        let Some(cover) = cover else {
            return Some((page, BTreeSet::from([1]), BTreeSet::from([0])));
        };
        let values = self.stored[&self.id(None, cover.source)].values;
        let given = |present| -> BTreeSet<u16> {
            (0..values)
                .map(|open| (cover.read)(open, present))
                .collect()
        };
        let (with, without) = (given(true), given(false));
        Some((
            page,
            with.difference(&without).copied().collect(),
            without.difference(&with).copied().collect(),
        ))
    }

    /// The IR variable of a stored number already made, read on `card`.
    fn id(&self, card: Option<u16>, number: u16) -> VariableId {
        let id = if number == SCRATCH {
            VariableId(u32::from(card.expect("the scratch value is a card's")) << 16 | 105)
        } else {
            variable_id(&self.stack.name, number)
        };
        assert!(self.stored.contains_key(&id), "{id} was made by a read");
        id
    }

    fn stored_in(&self, card: Option<u16>, number: u16, set: &BTreeSet<u16>) -> Tri {
        let id = self.id(card, number);
        in_set(id, self.stored[&id].values, set)
    }

    /// The condition that `read` gives one of `set`.
    pub(crate) fn condition(&self, read: &Read, set: &BTreeSet<u16>) -> Tri {
        match read.source {
            Source::Fixed(value) => {
                if set.contains(&value) {
                    Tri::Always
                } else {
                    Tri::Never
                }
            }
            Source::Stored(id) => in_set(id, self.stored[&id].values, set),
            Source::Computed(Formula::Table {
                sources,
                eval,
                card,
            }) => {
                let domains: Vec<Vec<u16>> = sources
                    .iter()
                    .map(|&n| (0..self.stored[&self.id(card, n)].values).collect())
                    .collect();
                let mut rows = BTreeSet::new();
                let mut at = vec![0u16; sources.len()];
                loop {
                    if set.contains(&eval(&at)) {
                        rows.insert(at.clone());
                    }
                    let mut k = sources.len();
                    loop {
                        if k == 0 {
                            return factor(&domains, &rows, &|d, values| {
                                self.stored_in(card, sources[d], values)
                            });
                        }
                        k -= 1;
                        at[k] += 1;
                        if usize::from(at[k]) < domains[k].len() {
                            break;
                        }
                        at[k] = 0;
                    }
                }
            }
            Source::Computed(Formula::Bit { source, mask }) => {
                let set_bit = Tri::When(Condition::AnyBits {
                    variable: self.id(None, source),
                    mask,
                });
                Tri::any(set.iter().filter(|&&v| v < 2).map(|&v| {
                    if v == 1 {
                        set_bit.clone()
                    } else {
                        set_bit.clone().not()
                    }
                }))
            }
            Source::Computed(Formula::Equals { sources, values }) => {
                let all = Tri::all(sources.iter().zip(values).map(|(&n, &v)| {
                    let id = self.id(None, n);
                    in_set(id, self.stored[&id].values, &BTreeSet::from([v]))
                }));
                Tri::any(set.iter().filter(|&&v| v < 2).map(|&v| {
                    if v == 1 {
                        all.clone()
                    } else {
                        all.clone().not()
                    }
                }))
            }
            Source::Computed(Formula::PagePresent {
                book,
                mask,
                page,
                cover,
            }) => {
                let ending = self.id(None, ENDING);
                let present = Tri::all([
                    Tri::When(Condition::Compare {
                        variable: ending,
                        op: Comparison::Ne,
                        value: BOOKS_GONE,
                    }),
                    Tri::When(Condition::AnyBits {
                        variable: self.id(None, book),
                        mask,
                    })
                    .not(),
                    Tri::When(Condition::Compare {
                        variable: self.id(None, HELD_PAGE),
                        op: Comparison::Ne,
                        value: page,
                    }),
                ]);
                let Some(cover) = cover else {
                    return Tri::any(set.iter().filter(|&&v| v < 2).map(|&v| {
                        if v == 1 {
                            present.clone()
                        } else {
                            present.clone().not()
                        }
                    }));
                };
                // For the page there and not, the cover's values that give one of `set`.
                let source = self.id(None, cover.source);
                let values = self.stored[&source].values;
                Tri::any([true, false].map(|there| {
                    let open: BTreeSet<u16> = (0..values)
                        .filter(|&open| set.contains(&(cover.read)(open, there)))
                        .collect();
                    let page = if there {
                        present.clone()
                    } else {
                        present.clone().not()
                    };
                    Tri::all([in_set(source, values, &open), page])
                }))
            }
            Source::Computed(Formula::CourtyardBox { mask }) => {
                let open = Tri::When(Condition::AnyBits {
                    variable: self.id(None, COURTYARD_BOXES),
                    mask,
                });
                Tri::any(set.iter().map(|&v| match v {
                    1 => open.clone().not(),
                    2 => open.clone(),
                    _ => Tri::Never,
                }))
            }
        }
    }

    /// The IR variables for every stored value used, with their lives. `scenes` gives
    /// the scenes lowered from each card; `index` names the cards that use each number.
    pub(crate) fn variables(
        &self,
        used: &BTreeSet<VariableId>,
        scenes: &BTreeMap<u16, Vec<SceneId>>,
        index: &VariableIndex,
    ) -> Vec<IrVariable> {
        let every: Vec<SceneId> = scenes.values().flatten().copied().collect();
        let of_cards = |cards: &mut dyn Iterator<Item = u16>| -> Vec<SceneId> {
            let mut list: Vec<SceneId> = cards
                .filter_map(|c| scenes.get(&c))
                .flatten()
                .copied()
                .collect();
            list.sort_unstable();
            list.dedup();
            list
        };
        used.iter()
            .map(|id| {
                let s = self.stored[id];
                let life = match (s.card, s.life) {
                    (Some(card), _) => IrLife::Local(of_cards(&mut [card].into_iter())),
                    (None, Life::Progress) => IrLife::Progress,
                    (None, Life::Age) if self.stack.name == "myst" => IrLife::Game,
                    (None, Life::Age | Life::Visit) => IrLife::Local(every.clone()),
                    // The cards whose data uses it, and those the lowering uses it on
                    // for state the engine keeps, such as a book's page.
                    (None, Life::Card) => IrLife::Local(of_cards(
                        &mut index
                            .uses
                            .get(&s.number)
                            .into_iter()
                            .flatten()
                            .map(|u| u.card)
                            .chain(self.used_on.get(id).into_iter().flatten().copied()),
                    )),
                };
                IrVariable {
                    id: *id,
                    values: s.values,
                    initial: s.initial.min(s.values - 1),
                    life,
                }
            })
            .collect()
    }

    /// The stored values a read depends on, as IR variables.
    pub(crate) fn sources_of(&self, read: &Read) -> Vec<VariableId> {
        match read.source {
            Source::Fixed(_) => Vec::new(),
            Source::Stored(id) => vec![id],
            Source::Computed(Formula::Table { sources, card, .. }) => {
                sources.iter().map(|&n| self.id(card, n)).collect()
            }
            Source::Computed(Formula::Bit { source, .. }) => vec![self.id(None, source)],
            Source::Computed(Formula::Equals { sources, .. }) => {
                sources.iter().map(|&n| self.id(None, n)).collect()
            }
            Source::Computed(Formula::PagePresent { book, cover, .. }) => {
                let mut sources = vec![
                    self.id(None, ENDING),
                    self.id(None, book),
                    self.id(None, HELD_PAGE),
                ];
                sources.extend(cover.map(|c| self.id(None, c.source)));
                sources
            }
            Source::Computed(Formula::CourtyardBox { .. }) => {
                vec![self.id(None, COURTYARD_BOXES)]
            }
        }
    }
}

impl StateModel<'_> {
    /// The value a read gives when each stored value is what `value` says, for a read
    /// of a stored value or of a formula over a few of them; `None` for any other read.
    pub(crate) fn eval(&self, read: &Read, value: &impl Fn(VariableId) -> u16) -> Option<u16> {
        match read.source {
            Source::Fixed(v) => Some(v),
            Source::Stored(id) => Some(value(id)),
            Source::Computed(Formula::Table {
                sources,
                eval,
                card,
            }) => {
                let values: Vec<u16> = sources.iter().map(|&n| value(self.id(card, n))).collect();
                Some(eval(&values))
            }
            Source::Computed(Formula::Bit { source, mask }) => {
                Some(u16::from(value(self.id(None, source)) & mask != 0))
            }
            Source::Computed(Formula::CourtyardBox { mask }) => {
                Some(1 + u16::from(value(self.id(None, COURTYARD_BOXES)) & mask != 0))
            }
            _ => None,
        }
    }

    /// The value any read gives when each stored value is what `value` says.
    pub(crate) fn eval_any(&self, read: &Read, value: &impl Fn(VariableId) -> u16) -> u16 {
        match read.source {
            Source::Computed(Formula::PagePresent {
                book,
                mask,
                page,
                cover,
            }) => {
                let present = value(self.id(None, ENDING)) != BOOKS_GONE
                    && value(self.id(None, book)) & mask == 0
                    && value(self.id(None, HELD_PAGE)) != page;
                match cover {
                    Some(c) => (c.read)(value(self.id(None, c.source)), present),
                    None => u16::from(present),
                }
            }
            Source::Computed(Formula::Equals { sources, values }) => u16::from(
                sources
                    .iter()
                    .zip(values)
                    .all(|(&n, &v)| value(self.id(None, n)) == v),
            ),
            _ => self.eval(read, value).expect("a read of stored state"),
        }
    }

    /// The number of values and the initial value of an IR variable already made.
    pub(crate) fn range(&self, id: VariableId) -> (u16, u16) {
        let s = self.stored[&id];
        (s.values, s.initial.min(s.values - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_other_than_myst_island_keep_their_own_variables_apart() {
        assert_eq!(variable_id("myst", 10), VariableId(10));
        assert_eq!(variable_id("myst", HELD_PAGE), VariableId(1000));
        assert_eq!(variable_id("stone", HELD_PAGE), VariableId(1000));
        assert_eq!(variable_id("selen", ENDING), VariableId(106));
        assert_eq!(variable_id("stone", 5), VariableId(1 << 16 | 5));
        assert_eq!(variable_id("dunny", 1100), VariableId(5 << 16 | 1100));
        assert_eq!(variable_id("mechan", 1100), VariableId(2 << 16 | 1100));
    }

    const V: VariableId = VariableId(7);
    const W: VariableId = VariableId(8);

    fn cmp(variable: VariableId, op: Comparison, value: u16) -> Condition {
        Condition::Compare {
            variable,
            op,
            value,
        }
    }

    fn set(values: &[u16]) -> BTreeSet<u16> {
        values.iter().copied().collect()
    }

    #[test]
    fn a_set_of_values_takes_the_simplest_comparison() {
        assert_eq!(in_set(V, 5, &set(&[])), Tri::Never);
        assert_eq!(in_set(V, 3, &set(&[0, 1, 2])), Tri::Always);
        assert_eq!(
            in_set(V, 5, &set(&[3])),
            Tri::When(cmp(V, Comparison::Eq, 3))
        );
        assert_eq!(
            in_set(V, 5, &set(&[0, 1, 3, 4])),
            Tri::When(cmp(V, Comparison::Ne, 2))
        );
        assert_eq!(
            in_set(V, 5, &set(&[0, 1, 2])),
            Tri::When(cmp(V, Comparison::Le, 2))
        );
        assert_eq!(
            in_set(V, 6, &set(&[3, 4, 5])),
            Tri::When(cmp(V, Comparison::Ge, 3))
        );
        assert_eq!(
            in_set(V, 6, &set(&[2, 3])),
            Tri::When(Condition::And(vec![
                cmp(V, Comparison::Ge, 2),
                cmp(V, Comparison::Le, 3)
            ]))
        );
        assert_eq!(
            in_set(V, 6, &set(&[1, 4])),
            Tri::When(Condition::Or(vec![
                cmp(V, Comparison::Eq, 1),
                cmp(V, Comparison::Eq, 4)
            ]))
        );
        // Values out of range are ignored.
        assert_eq!(
            in_set(V, 2, &set(&[1, 9])),
            Tri::When(cmp(V, Comparison::Eq, 1))
        );
    }

    #[test]
    fn factoring_leaves_out_what_does_not_matter() {
        let domains = vec![vec![0, 1, 2], vec![0, 1]];
        let leaf = |d: usize, values: &BTreeSet<u16>| {
            in_set(if d == 0 { V } else { W }, [3, 2][d], values)
        };
        let rows = |list: &[[u16; 2]]| list.iter().map(|r| r.to_vec()).collect();
        // Every value of W with V = 1: W does not matter.
        assert_eq!(
            factor(&domains, &rows(&[[1, 0], [1, 1]]), &leaf),
            Tri::When(cmp(V, Comparison::Eq, 1))
        );
        // V = 0 and 2 lead to the same rest, and merge.
        assert_eq!(
            factor(&domains, &rows(&[[0, 1], [2, 1]]), &leaf),
            Tri::When(Condition::And(vec![
                cmp(V, Comparison::Ne, 1),
                cmp(W, Comparison::Eq, 1)
            ]))
        );
        assert_eq!(factor(&domains, &rows(&[]), &leaf), Tri::Never);
        let all: Vec<[u16; 2]> = (0..3).flat_map(|v| [[v, 0], [v, 1]]).collect();
        assert_eq!(factor(&domains, &rows(&all), &leaf), Tri::Always);
        // Different rests give one term each.
        assert_eq!(
            factor(&domains, &rows(&[[0, 0], [1, 1], [1, 0]]), &leaf),
            Tri::When(Condition::Or(vec![
                Condition::And(vec![cmp(V, Comparison::Eq, 0), cmp(W, Comparison::Eq, 0)]),
                cmp(V, Comparison::Eq, 1),
            ]))
        );
    }
}
