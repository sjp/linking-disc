//! Counting the looks of every card: how many distinct stills a card can show, and how
//! many distinct menus (a still with the set of buttons that are live on it) the DVD
//! needs for it. `docs/lowering.md` (State variants) gives the method and the numbers.
//!
//! The count is an upper bound. For each card it collects the places whose look or
//! buttons depend on state: the card's image block, the image lists of its image
//! switches, state that age handlers draw (a table below), the branches of its
//! switches (a value whose branch is empty leaves no button), hotspots that handlers
//! enable under a condition, and hotspots that scripts on the card turn on and off.
//! Each variable named there is traced back to the stored state it is computed from,
//! with the ranges of the planned redesigns; places whose variables share stored state
//! are counted together. The count of a group is the number of distinct looks its
//! variables can produce, taken one value combination at a time, and never more than
//! the number of combinations of the stored state behind it. Groups multiply.

use std::collections::BTreeSet;

use ld_mohawk::{Action, CardImage, Opcode, Script};

use crate::{Card, Kind, Stack, lookup};

/// The switch and image-list variable that stands for no variable (*guess*).
const NO_VARIABLE: u16 = 0xFFFF;
/// Hotspot kinds whose switch is followed by an image list on a variable.
pub(crate) const IMAGE_SWITCH_KINDS: [u16; 4] = [8, 10, 11, 12];
/// The flag bit of a hotspot that is enabled in the data.
const ENABLED: u16 = 2;
/// The hotspot index in an enable or disable entry that stands for the hotspot itself.
pub(crate) const THIS_HOTSPOT: u16 = 0xFFFF;
/// The card scratch variable, which each card uses with its own range.
pub(crate) const SCRATCH: u16 = 105;
/// The most value combinations of one group that are tried one by one; above it, each
/// variable is counted on its own and the counts multiply.
const ENUMERATION_LIMIT: u128 = 1 << 20;

/// Computed variables and the stored state each is computed from, by archive. The global
/// numbers (held page 1000, the books 1001 and 1002, the ending 106) are shared by every
/// age. A computed variable missing here counts as stored state of its own range.
const SOURCES: &[(&str, u16, &[u16])] = &[
    ("myst", 1, &[0, 106]),
    ("myst", 13, &[1100]),
    ("myst", 14, &[1100]),
    ("myst", 15, &[1100, 40, 10]),
    ("myst", 16, &[1100]),
    ("myst", 23, &[1101, 1102, 1103, 1104, 1105, 1106]),
    ("myst", 24, &[1000, 1001, 1002]),
    ("myst", 25, &[1000, 1001, 1002]),
    ("myst", 26, &[SCRATCH, 1107]),
    ("myst", 27, &[SCRATCH, 1107]),
    ("myst", 28, &[SCRATCH, 1107]),
    ("myst", 29, &[SCRATCH, 1107]),
    ("myst", 30, &[SCRATCH, 1107]),
    ("myst", 31, &[SCRATCH, 1107]),
    ("myst", 32, &[SCRATCH, 1107]),
    ("myst", 33, &[SCRATCH, 1107]),
    ("myst", 34, &[1108, 1109, 1110]),
    ("myst", 35, &[1108]),
    ("myst", 36, &[1108]),
    ("myst", 37, &[1111, 1112]),
    ("myst", 43, &[1111, 1112]),
    ("myst", 44, &[1119, 1120]),
    ("myst", 45, &[1108, 1109, 1110]),
    ("myst", 46, &[1001]),
    ("myst", 47, &[1002]),
    ("myst", 48, &[4, 10]),
    ("myst", 49, &[1119]),
    ("myst", 51, &[1108, 1110]),
    ("myst", 52, &[1119]),
    ("myst", 53, &[1119]),
    ("myst", 54, &[1119]),
    ("myst", 55, &[1119]),
    ("myst", 56, &[1119]),
    ("myst", 57, &[1119]),
    ("myst", 58, &[1119]),
    ("myst", 59, &[1119]),
    ("myst", 60, &[1119]),
    ("myst", 61, &[1119]),
    ("myst", 62, &[1119, 1120]),
    ("myst", 63, &[1119, 1120]),
    ("myst", 64, &[1119, 1120]),
    ("myst", 65, &[1119, 1120]),
    // The observatory's date and time, standing for the four settings 1126–1129.
    ("myst", 73, &[1126]),
    ("myst", 74, &[1126]),
    ("myst", 75, &[1126]),
    ("myst", 76, &[1126]),
    ("myst", 77, &[1126]),
    ("myst", 78, &[1126]),
    ("myst", 79, &[1126]),
    ("myst", 80, &[1126]),
    ("myst", 81, &[1126]),
    ("myst", 82, &[1126]),
    ("myst", 83, &[1126]),
    ("myst", 88, &[1126]),
    ("myst", 93, &[1120]),
    ("myst", 94, &[1120]),
    ("myst", 95, &[72]),
    ("myst", 96, &[1119, 1120]),
    ("myst", 97, &[1119, 1120]),
    ("myst", 99, &[1118]),
    ("myst", 102, &[1000, 1001, 1002]),
    ("myst", 103, &[1000, 1001, 1002]),
    ("myst", 305, &[98, 1118]),
    ("myst", 306, &[98, 1118]),
    ("myst", 307, &[98, 1118]),
    ("channel", 3, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 4, &[6, 8, 9, 10, 11, 12, 13, 14]),
    ("channel", 7, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 15, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 19, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 20, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 21, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 22, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 23, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 24, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 25, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 26, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 27, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 28, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 29, &[8, 9, 10, 11, 12, 13, 14]),
    ("channel", 31, &[6, 8, 9, 10, 11, 12, 13, 14]),
    ("channel", 32, &[6, 8, 9, 10, 11, 12, 13, 14]),
    ("channel", 33, &[16, SCRATCH]),
    ("channel", 102, &[18, 1000, 1001, 1002]),
    ("channel", 103, &[1000, 1001, 1002]),
    ("mechan", 2, &[3, 1000, 1001, 1002]),
    ("mechan", 6, &[5]),
    ("mechan", 7, &[11]),
    ("mechan", 15, &[4, 16, 17, 18, 19]),
    ("mechan", 20, &[1100]),
    ("mechan", 21, &[1100]),
    ("mechan", 22, &[1100]),
    ("mechan", 102, &[1000, 1001, 1002]),
    ("mechan", 103, &[1000, 1001, 1002]),
    ("selen", 7, &[1100]),
    ("selen", 9, &[1101]),
    ("selen", 10, &[1101]),
    ("selen", 11, &[1101]),
    ("selen", 12, &[1101]),
    ("selen", 13, &[1101]),
    // The angle digits show the selected source's angle: 1102 stands for it.
    ("selen", 14, &[1101, 1102]),
    ("selen", 15, &[1101, 1102]),
    ("selen", 16, &[1101, 1102]),
    ("selen", 17, &[1101, 1102]),
    ("selen", 31, &[1100]),
    ("selen", 32, &[1100]),
    ("selen", 33, &[1100]),
    ("selen", 102, &[1000, 1001, 1002]),
    ("selen", 103, &[1000, 1001, 1002]),
    ("stone", 0, &[1100]),
    ("stone", 1, &[1100]),
    ("stone", 2, &[1100]),
    ("stone", 3, &[1100, 6, 10]),
    ("stone", 4, &[1100, 6, 10]),
    ("stone", 11, &[7, 8]),
    ("stone", 12, &[5, 8]),
    ("stone", 13, &[14, 1100]),
    ("stone", 19, &[18, 16]),
    ("stone", 30, &[14, 16]),
    ("stone", 31, &[14]),
    ("stone", 33, &[15, 14]),
    ("stone", 35, &[21, 1000, 1001, 1002]),
    ("stone", 36, &[SCRATCH, 16]),
    ("stone", 102, &[1000, 1001, 1002]),
    ("stone", 103, &[1000, 1001, 1002]),
    ("dunny", 0, &[106]),
    ("dunny", 1, &[106]),
    ("dunny", 2, &[1100, 106, 1000]),
    ("intro", 0, &[1003]),
    ("credits", 1, &[106]),
];

/// Stored state counted with the range of its planned redesign rather than the
/// original's, and state that only this count names (from 2000), by archive.
const RANGES: &[(&str, u16, u16)] = &[
    // The tower: none or one of the four recognised positions.
    ("myst", 1100, 5),
    // The observatory: a small set of dates, about 4 bits; 1126 stands for the four
    // settings together.
    ("myst", 1126, 16),
    // The imager erase: one armed flag.
    ("myst", 310, 2),
    // The receiver: the selected source's angle in coarse steps, about 6 bits.
    ("selen", 1102, 64),
    // The telescope: a few fixed views, stepped with buttons.
    ("stone", 2000, 8),
];

/// Computed variables that the planned redesigns read as one value: the Mechanical
/// elevator's cog is shown at rest, and its three crystals, which light while the
/// pointer is over them, unlit.
pub(crate) const FIXED: &[(&str, u16, u16)] = &[
    ("mechan", 12, 5),
    ("mechan", 20, 0),
    ("mechan", 21, 0),
    ("mechan", 22, 0),
];

/// Places that age handlers draw from state that no image list on the card names, by
/// archive and card: the numbers of the state, catalogued or from [`RANGES`].
const DRAWN: &[(&str, u16, &[u16])] = &[
    // The fireplace grid's 48 buttons.
    ("myst", 4162, &[1101, 1102, 1103, 1104, 1105, 1106]),
    // The clock tower's three gears and weight.
    ("myst", 4113, &[1113, 1114, 1115, 1116]),
    // The tower's line on the map.
    ("myst", 4378, &[1100]),
    // The observatory's view, computed from the date.
    ("myst", 4500, &[1126]),
    // The rocket's five sliders.
    ("myst", 4530, &[1121, 1122, 1123, 1124, 1125]),
    // The dock imager's picture.
    ("myst", 4698, &[51, 45]),
    // The imager erase button lit.
    ("myst", 4709, &[310]),
    // The fortress's gears at its direction.
    ("mechan", 6156, &[5]),
    // The maze runner's window: the view at the position and direction.
    ("selen", 1191, &[1100, 25]),
    // The sound lock's five sliders, drawn at their stored positions.
    ("selen", 1147, &[20, 21, 22, 23, 24]),
    // The receiver's dish view, for the selected source at its angle.
    ("selen", 1245, &[1101, 1102]),
    // The drawers.
    ("stone", 2004, &[21]),
    ("stone", 2197, &[21]),
    // The battery gauge, which follows the power after the redesign.
    ("stone", 2160, &[14]),
    // The telescope's view, with the lighthouse lit by the power.
    ("stone", 2218, &[2000, 14]),
];

/// The age handler, by archive, that opens a book at its first page: its first argument
/// is the page count, and each page is a picture of its own. The page is state 1130.
const BOOK: (&str, u16, u16) = ("myst", 200, 1130);

/// Cards whose hotspots an age handler enables by a variable, by archive and card.
const ENABLED_BY: &[(&str, u16, u16)] = &[
    ("myst", 4134, 10),
    ("myst", 4149, 10),
    ("myst", 4601, 72),
    ("myst", 4630, 72),
    ("myst", 4642, 72),
    ("mechan", 6027, 0),
    ("mechan", 6238, 1),
    ("mechan", 6159, 10),
    ("stone", 2004, 34),
];

/// Variables of image lists that only time an animation, and so give no still of their
/// own on the disc, by archive and card (0: every card).
pub(crate) const TRANSIENT: &[(&str, u16, u16)] = &[
    // The tower map is shown drawn.
    ("myst", 0, 304),
    // Blink phases: the tower map's label, the observatory's go button.
    ("myst", 4378, SCRATCH),
    ("myst", 4500, SCRATCH),
];

/// The counts of one card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardVariants {
    /// The card.
    pub card: u16,
    /// Distinct stills: different pictures the card can show.
    pub stills: u128,
    /// Distinct menus: different pairs of a still and the set of live buttons.
    pub menus: u128,
    /// The variables and state numbers its look or buttons depend on.
    pub depends_on: BTreeSet<u16>,
    /// The distinct sets of enabled hotspots that scripts on the card can switch
    /// between, 1 if none.
    pub enable_sets: u128,
}

/// The counts of every card of one stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variants {
    /// The stack's name.
    pub stack: String,
    /// One entry per card, in card order.
    pub cards: Vec<CardVariants>,
}

impl Variants {
    /// Counts the stills and menus of every card of the stack.
    pub fn count(stack: &Stack) -> Self {
        let model = Model { stack: &stack.name };
        Self {
            stack: stack.name.clone(),
            cards: stack.cards.values().map(|c| model.card(c)).collect(),
        }
    }

    /// All stills.
    pub fn stills(&self) -> u128 {
        self.cards.iter().fold(0, |n, c| n.saturating_add(c.stills))
    }

    /// All menus.
    pub fn menus(&self) -> u128 {
        self.cards.iter().fold(0, |n, c| n.saturating_add(c.menus))
    }

    /// The cards with more than one menu.
    pub fn varying(&self) -> usize {
        self.cards.iter().filter(|c| c.menus > 1).count()
    }
}

/// What a place shows or does for the values of its variables.
#[derive(Clone, Debug)]
enum Effect {
    /// An image list or the card's image block: the value picks an entry, given as the
    /// position of the first entry that draws the same.
    Images { ids: Vec<u16>, one_entry_rule: bool },
    /// Drawn by a handler: every value combination looks different.
    Drawn,
    /// A switch: whether the branch for the value leaves a live button.
    Branches(Vec<bool>),
    /// Hotspots enabled by a handler: every value may give another button set.
    Enabled,
}

impl Effect {
    fn is_look(&self) -> bool {
        matches!(self, Self::Images { .. } | Self::Drawn)
    }

    /// What the place gives for the values of its variables, in order.
    fn token(&self, values: &[u16]) -> Vec<u16> {
        match self {
            Self::Images {
                ids,
                one_entry_rule,
            } => {
                let v = values[0];
                let id = if *one_entry_rule && ids.len() == 1 {
                    (v != 0).then_some(ids[0])
                } else {
                    ids.get(usize::from(v)).copied()
                };
                vec![id.unwrap_or(NO_VARIABLE)]
            }
            Self::Drawn | Self::Enabled => values.to_vec(),
            Self::Branches(live) => {
                let v = usize::from(values[0]);
                let on = if live.len() == 1 {
                    v != 0 && live[0]
                } else {
                    live.get(v).copied().unwrap_or(false)
                };
                vec![u16::from(on)]
            }
        }
    }
}

/// One place of a card that depends on variables.
#[derive(Clone, Debug)]
struct Place {
    vars: Vec<u16>,
    effect: Effect,
}

struct Model<'a> {
    stack: &'a str,
}

impl Model<'_> {
    fn table<T: Copy>(&self, rows: &[(&str, u16, T)], number: u16) -> Option<T> {
        rows.iter()
            .find(|(s, n, _)| *s == self.stack && *n == number)
            .map(|r| r.2)
    }

    /// The values a variable can hold as stored state: its range, or the redesign's.
    fn range(&self, number: u16) -> u16 {
        self.table(RANGES, number)
            .or_else(|| lookup(self.stack, number).map(|v| v.values))
            .unwrap_or(1)
            .max(1)
    }

    /// The values a place sees for a variable: what a read gives, or for drawn
    /// state, the stored values.
    fn values(&self, card: &Card, number: u16, drawn: bool) -> Vec<u16> {
        if let Some(value) = self.table(FIXED, number) {
            return vec![value];
        }
        if number == BOOK.2 && self.stack == BOOK.0 {
            return (0..book_pages(card).max(1)).collect();
        }
        if number == SCRATCH {
            return (0..scratch_range(card)).collect();
        }
        match lookup(self.stack, number).map(|v| v.kind) {
            Some(Kind::Constant(c)) => vec![c],
            Some(Kind::StoredReadsAs(_, c)) if !drawn => vec![c],
            Some(Kind::Parameter) => vec![0],
            _ => (0..self.range(number)).collect(),
        }
    }

    /// The stored state a variable is computed from; itself if it is stored.
    fn sources(&self, number: u16) -> Vec<u16> {
        if self.table(FIXED, number).is_some() {
            return Vec::new();
        }
        match lookup(self.stack, number).map(|v| v.kind) {
            Some(Kind::Constant(_) | Kind::Parameter) => Vec::new(),
            Some(Kind::Computed) => self
                .table(SOURCES, number)
                .map_or_else(|| vec![number], <[u16]>::to_vec),
            _ => vec![number],
        }
    }

    fn source_range(&self, card: &Card, number: u16) -> u128 {
        if number == BOOK.2 && self.stack == BOOK.0 {
            return book_pages(card).max(1).into();
        }
        if number == SCRATCH {
            return scratch_range(card).into();
        }
        self.range(number).into()
    }

    fn transient(&self, card: u16, var: u16) -> bool {
        TRANSIENT
            .iter()
            .any(|&(s, c, v)| s == self.stack && (c == 0 || c == card) && v == var)
    }

    fn places(&self, card: &Card) -> Vec<Place> {
        let mut places = Vec::new();
        let mut images = |var: u16, ids: &[u16], one_entry_rule: bool| {
            if var != NO_VARIABLE && !self.transient(card.id, var) {
                places.push(Place {
                    vars: vec![var],
                    effect: Effect::Images {
                        ids: ids.to_vec(),
                        one_entry_rule,
                    },
                });
            }
        };
        if let CardImage::Conditional {
            variable,
            images: ids,
        } = &card.view.image
        {
            images(*variable, &first_equal(ids), false);
        }
        for hotspot in &card.hotspots {
            if let Ok(Action::Switch { rest, .. }) = &hotspot.action
                && IMAGE_SWITCH_KINDS.contains(&hotspot.record.kind)
                && let Some((var, ids)) = image_list(rest)
            {
                images(var, &ids, true);
            }
        }
        for hotspot in &card.hotspots {
            if let Ok(Action::Switch {
                variable, branches, ..
            }) = &hotspot.action
                && *variable != NO_VARIABLE
                && !branches.is_empty()
            {
                let live = branches
                    .iter()
                    .map(|b| b.scripts().iter().any(|s| !s.entries.is_empty()))
                    .collect();
                places.push(Place {
                    vars: vec![*variable],
                    effect: Effect::Branches(live),
                });
            }
        }
        for &(stack, id, dims) in DRAWN {
            if stack == self.stack && id == card.id {
                places.push(Place {
                    vars: dims.to_vec(),
                    effect: Effect::Drawn,
                });
            }
        }
        if self.stack == BOOK.0 && book_pages(card) > 0 {
            places.push(Place {
                vars: vec![BOOK.2],
                effect: Effect::Drawn,
            });
        }
        for &(stack, id, var) in ENABLED_BY {
            if stack == self.stack && id == card.id {
                places.push(Place {
                    vars: vec![var],
                    effect: Effect::Enabled,
                });
            }
        }
        places
    }

    fn card(&self, card: &Card) -> CardVariants {
        let places = self.places(card);
        let mut stills: u128 = 1;
        let mut menus: u128 = 1;
        let mut depends_on = BTreeSet::new();
        for group in self.groups(&places) {
            let group: Vec<&Place> = group.iter().map(|&i| &places[i]).collect();
            let (looks, pairs) = self.distinct(card, &group);
            let sources: BTreeSet<u16> = group.iter().flat_map(|p| self.place_sources(p)).collect();
            let bound = sources
                .iter()
                .fold(1u128, |n, &s| n.saturating_mul(self.source_range(card, s)));
            stills = stills.saturating_mul(looks.min(bound));
            menus = menus.saturating_mul(pairs.min(bound));
            depends_on.extend(group.iter().flat_map(|p| p.vars.iter().copied()));
        }
        let enable_sets = enable_sets(card);
        CardVariants {
            card: card.id,
            stills,
            menus: menus.saturating_mul(enable_sets),
            depends_on,
            enable_sets,
        }
    }

    fn place_sources(&self, place: &Place) -> Vec<u16> {
        match place.effect {
            Effect::Drawn => place
                .vars
                .iter()
                .flat_map(|&v| match lookup(self.stack, v).map(|e| e.kind) {
                    Some(Kind::StoredReadsAs(..)) => vec![v],
                    _ => self.sources(v),
                })
                .collect(),
            _ => place.vars.iter().flat_map(|&v| self.sources(v)).collect(),
        }
    }

    /// The places, by index, grouped so that places whose variables share stored state
    /// are together.
    fn groups(&self, places: &[Place]) -> Vec<Vec<usize>> {
        let keys: Vec<BTreeSet<u16>> = places
            .iter()
            .map(|p| {
                let mut k: BTreeSet<u16> = self.place_sources(p).into_iter().collect();
                k.extend(p.vars.iter().copied());
                k
            })
            .collect();
        let mut groups: Vec<(BTreeSet<u16>, Vec<usize>)> = Vec::new();
        for (i, key) in keys.into_iter().enumerate() {
            let mut merged = (key, vec![i]);
            groups.retain(|(k, members)| {
                if k.is_disjoint(&merged.0) {
                    true
                } else {
                    merged.0.extend(k.iter().copied());
                    merged.1.extend(members.iter().copied());
                    false
                }
            });
            groups.push(merged);
        }
        groups
            .into_iter()
            .map(|(_, mut members)| {
                members.sort_unstable();
                members
            })
            .collect()
    }

    /// The distinct looks of a group of places, and the distinct pairs of a look and
    /// a button set, over the value combinations of their variables.
    fn distinct(&self, card: &Card, group: &[&Place]) -> (u128, u128) {
        let mut vars: Vec<(u16, bool)> = Vec::new();
        for place in group {
            let drawn = matches!(place.effect, Effect::Drawn);
            for &v in &place.vars {
                if !vars.iter().any(|&(w, d)| w == v && d == drawn) {
                    vars.push((v, drawn));
                }
            }
        }
        let domains: Vec<Vec<u16>> = vars
            .iter()
            .map(|&(v, drawn)| self.values(card, v, drawn))
            .collect();
        let combinations = domains
            .iter()
            .fold(1u128, |n, d| n.saturating_mul(d.len() as u128));
        if combinations <= ENUMERATION_LIMIT {
            return tally(group, &vars, &domains, None);
        }
        let mut looks: u128 = 1;
        let mut pairs: u128 = 1;
        for i in 0..vars.len() {
            let (l, p) = tally(group, &vars, &domains, Some(i));
            looks = looks.saturating_mul(l);
            pairs = pairs.saturating_mul(p);
        }
        (looks, pairs)
    }
}

/// Counts distinct looks and pairs over every combination of the variables' values, or,
/// with `only`, over the values of that one variable, the places that do not name it
/// left out.
fn tally(
    group: &[&Place],
    vars: &[(u16, bool)],
    domains: &[Vec<u16>],
    only: Option<usize>,
) -> (u128, u128) {
    let mut looks = BTreeSet::new();
    let mut pairs = BTreeSet::new();
    let mut at = vec![0usize; vars.len()];
    let free: Vec<usize> = match only {
        Some(i) => vec![i],
        None => (0..vars.len()).collect(),
    };
    loop {
        let mut look = Vec::new();
        let mut buttons = Vec::new();
        for place in group {
            let drawn = matches!(place.effect, Effect::Drawn);
            let index = |v: u16| vars.iter().position(|&(w, d)| w == v && d == drawn);
            if let Some(i) = only
                && !place.vars.iter().any(|&v| index(v) == Some(i))
            {
                continue;
            }
            let values: Vec<u16> = place
                .vars
                .iter()
                .map(|&v| index(v).map_or(0, |i| domains[i][at[i]]))
                .collect();
            let token = place.effect.token(&values);
            if place.effect.is_look() {
                look.extend(token);
            } else {
                buttons.extend(token);
            }
        }
        pairs.insert((look.clone(), buttons));
        looks.insert(look);
        // Next combination of the free variables.
        let mut k = 0;
        loop {
            let Some(&i) = free.get(k) else {
                return (looks.len() as u128, pairs.len() as u128);
            };
            at[i] += 1;
            if at[i] < domains[i].len() {
                break;
            }
            at[i] = 0;
            k += 1;
        }
    }
}

/// The variable and entries of an image list: a variable, a count, then per entry an
/// image ID and the rectangle of the image to draw, or an image ID and `0xFFFF` alone.
/// Each entry is given as the position of the first entry equal to it, as many entries
/// draw different parts of one image.
fn image_list(rest: &[u16]) -> Option<(u16, Vec<u16>)> {
    let var = *rest.first()?;
    let count = *rest.get(1)?;
    let mut at = 2;
    let mut entries = Vec::new();
    for _ in 0..count {
        let len = if *rest.get(at + 1)? == NO_VARIABLE {
            2
        } else {
            5
        };
        entries.push(rest.get(at..at + len)?);
        at += len;
    }
    Some((var, first_equal(&entries)))
}

/// For each item, the position of the first item equal to it.
fn first_equal<T: PartialEq>(items: &[T]) -> Vec<u16> {
    items
        .iter()
        .map(|item| {
            let first = items.iter().position(|i| i == item).unwrap_or(0);
            u16::try_from(first).unwrap_or(u16::MAX)
        })
        .collect()
}

/// The page count of a book card: the first argument of its book handler, 0 if it has
/// none.
fn book_pages(card: &Card) -> u16 {
    card.init
        .iter()
        .flat_map(|s| &s.entries)
        .find(|e| e.opcode == Opcode::Handler(BOOK.1))
        .and_then(|e| e.args.first().copied())
        .unwrap_or(0)
}

/// The values the scratch variable takes on a card: as many as its longest image list
/// or switch on the card has entries, at least two.
pub(crate) fn scratch_range(card: &Card) -> u16 {
    let mut n = 2usize;
    for hotspot in &card.hotspots {
        if let Ok(Action::Switch {
            variable,
            branches,
            rest,
        }) = &hotspot.action
        {
            if *variable == SCRATCH {
                n = n.max(branches.len());
            }
            if IMAGE_SWITCH_KINDS.contains(&hotspot.record.kind)
                && let Some((SCRATCH, ids)) = image_list(rest)
            {
                n = n.max(ids.len());
            }
        }
    }
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// The sets of enabled hotspots the card can reach from its data and `INIT` script by
/// clicking hotspots whose scripts enable, disable or flip others and stay on the card.
/// Every branch of a switch counts, whatever its variable holds.
fn enable_sets(card: &Card) -> u128 {
    let switching = |s: &Script| {
        s.entries.iter().any(|e| {
            matches!(
                e.opcode,
                Opcode::EnableHotspots | Opcode::DisableHotspots | Opcode::ToggleHotspots
            )
        })
    };
    let stays = |s: &Script| {
        s.entries
            .iter()
            .all(|e| e.card_change().is_none() && e.opcode != Opcode::ChangeStack)
    };
    let moves: Vec<(u16, &Script)> = card
        .hotspots
        .iter()
        .filter_map(|h| h.action.as_ref().ok().map(|a| (h.index(), a)))
        .flat_map(|(i, a)| a.scripts().into_iter().map(move |s| (i, s)))
        .filter(|&(_, s)| switching(s) && stays(s))
        .collect();
    if moves.is_empty() {
        return 1;
    }
    let mut start: u64 = card
        .hotspots
        .iter()
        .filter(|h| h.record.flags & ENABLED != 0)
        .fold(0, |m, h| m | bit(h.index()));
    if let Some(init) = &card.init {
        start = apply(start, init, None);
    }
    let mut seen = BTreeSet::from([start]);
    let mut queue = vec![start];
    while let Some(state) = queue.pop() {
        for &(hotspot, script) in &moves {
            if state & bit(hotspot) != 0 {
                let next = apply(state, script, Some(hotspot));
                if seen.insert(next) {
                    queue.push(next);
                }
            }
        }
    }
    seen.len() as u128
}

fn bit(index: u16) -> u64 {
    1u64.checked_shl(index.into()).unwrap_or(0)
}

/// Applies the enable, disable and flip entries of a script to a set of enabled
/// hotspots; `hotspot` is the one whose script it is.
fn apply(mut state: u64, script: &Script, hotspot: Option<u16>) -> u64 {
    for e in &script.entries {
        let targets = e.args.iter().skip(1).filter_map(|&t| match t {
            THIS_HOTSPOT => hotspot,
            t => Some(t),
        });
        match e.opcode {
            Opcode::EnableHotspots => targets.for_each(|t| state |= bit(t)),
            Opcode::DisableHotspots => targets.for_each(|t| state &= !bit(t)),
            Opcode::ToggleHotspots => targets.for_each(|t| state ^= bit(t)),
            _ => {}
        }
    }
    state
}
