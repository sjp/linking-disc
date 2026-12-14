//! The variable catalogue: for every game variable of every age, and for the state the
//! engine keeps itself, its range, its value at the start of a new game, whether it holds
//! a value of its own and how long that value lives. `docs/variables.md` (the
//! catalogue) says what each one means and who writes it.
//!
//! Numbers below [`SYNTHETIC`] are the variable numbers of the data. State the engine
//! keeps without a variable number gets a synthetic number from [`SYNTHETIC`] up: from
//! 1000 for state shared by every age ([`GLOBAL`]), from 1100 within an age's table,
//! where a redesign for the remote may also add state of its own and pictures computed
//! from it. An age's table and [`GLOBAL`] together cover every number the age's data
//! names.

/// The first synthetic number: state the engine keeps that no variable names.
pub const SYNTHETIC: u16 = 1000;

/// One entry of the catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variable {
    /// The variable's number, or a synthetic number from [`SYNTHETIC`] up.
    pub number: u16,
    /// A short name, in our words.
    pub name: &'static str,
    /// What the number is.
    pub kind: Kind,
    /// The number of values: the variable takes values 0 to `values` − 1. For state
    /// that a puzzle redesign shrinks, the original's range (the doc gives both).
    pub values: u16,
    /// The value at the start of a new game (for a computed variable, the value it
    /// reads then).
    pub initial: u16,
}

/// What a catalogue number is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Holds a value of its own, which lives as long as the [`Life`] says.
    Stored(Life),
    /// Holds a value of its own but always reads as the constant (the Selenitic sound
    /// lock's sliders read 1 so that their image is drawn). The disc, which draws such a
    /// slider at its value itself, reads the value.
    StoredReadsAs(Life, u16),
    /// Holds nothing: the engine computes it from other state when it is read.
    Computed,
    /// Always reads as the value; nothing writes it.
    Constant(u16),
    /// Not a variable: the word is a parameter of the handler that names it.
    Parameter,
}

/// How long a stored value lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Life {
    /// Long-term progress: a candidate for the save code.
    Progress,
    /// Kept for the whole game (the original saves it), but puzzle state: a save code
    /// does not keep it, and loading one resets it.
    Age,
    /// Reset each time the age is entered (the original does not save it).
    Visit,
    /// Only meaningful on the card or cards that use it, and reset on entering them:
    /// the card-local state of different cards can share the same bits.
    Card,
}

impl Variable {
    /// The life of the value it holds, `None` if it holds none.
    pub fn life(&self) -> Option<Life> {
        match self.kind {
            Kind::Stored(life) | Kind::StoredReadsAs(life, _) => Some(life),
            _ => None,
        }
    }

    /// The bits it needs in a register: enough for its values if it holds a value of
    /// its own, else 0.
    pub fn bits(&self) -> u32 {
        match self.life() {
            Some(_) if self.values > 1 => u16::BITS - (self.values - 1).leading_zeros(),
            _ => 0,
        }
    }
}

/// The bits a table's stored values need, by [`Life`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bits {
    /// [`Life::Progress`].
    pub progress: u32,
    /// [`Life::Age`].
    pub age: u32,
    /// [`Life::Visit`].
    pub visit: u32,
    /// [`Life::Card`], summed over every card (the peak on one card is less).
    pub card: u32,
}

impl Bits {
    /// The bits of a table of the catalogue.
    pub fn of(variables: &[Variable]) -> Self {
        let mut bits = Self::default();
        for v in variables {
            let slot = match v.life() {
                Some(Life::Progress) => &mut bits.progress,
                Some(Life::Age) => &mut bits.age,
                Some(Life::Visit) => &mut bits.visit,
                Some(Life::Card) => &mut bits.card,
                None => continue,
            };
            *slot += v.bits();
        }
        bits
    }

    /// Every bit, whatever its life.
    pub fn total(&self) -> u32 {
        self.progress + self.age + self.visit + self.card
    }
}

/// The catalogue table of an archive, by name without `.dat`; `None` for an archive
/// that names no variable (`help`, `system`) or is not known.
pub fn catalogue(stack: &str) -> Option<&'static [Variable]> {
    Some(match stack {
        "myst" => MYST,
        "channel" => CHANNELWOOD,
        "mechan" => MECHANICAL,
        "selen" => SELENITIC,
        "stone" => STONESHIP,
        "dunny" => DNI,
        "intro" => INTRO,
        "credits" => CREDITS,
        _ => return None,
    })
}

/// The entry for a number in an archive: its own table first, then [`GLOBAL`].
pub fn lookup(stack: &str, number: u16) -> Option<&'static Variable> {
    let find = |table: &'static [Variable]| table.iter().find(|v| v.number == number);
    catalogue(stack).and_then(find).or_else(|| find(GLOBAL))
}

const fn stored(
    number: u16,
    name: &'static str,
    life: Life,
    values: u16,
    initial: u16,
) -> Variable {
    Variable {
        number,
        name,
        kind: Kind::Stored(life),
        values,
        initial,
    }
}

const fn computed(number: u16, name: &'static str, values: u16, initial: u16) -> Variable {
    Variable {
        number,
        name,
        kind: Kind::Computed,
        values,
        initial,
    }
}

const fn constant(number: u16, name: &'static str, value: u16) -> Variable {
    Variable {
        number,
        name,
        kind: Kind::Constant(value),
        values: value + 1,
        initial: value,
    }
}

const fn parameter(number: u16, name: &'static str) -> Variable {
    Variable {
        number,
        name,
        kind: Kind::Parameter,
        values: 0,
        initial: 0,
    }
}

use Life::{Age, Card, Progress, Visit};

/// State the engine shares between every age.
pub const GLOBAL: &[Variable] = &[
    stored(105, "card scratch", Card, 3, 0),
    stored(106, "ending", Progress, 5, 0),
    stored(1000, "held page", Progress, 14, 0),
    stored(1001, "red pages in the book", Progress, 128, 0),
    stored(1002, "blue pages in the book", Progress, 128, 0),
    computed(1003, "current age", 11, 7),
];

/// Myst Island (`myst`).
const MYST: &[Variable] = &[
    stored(0, "library bookcase shut", Age, 2, 1),
    computed(1, "library stair picture", 4, 0),
    stored(2, "cabin marker switch", Age, 2, 0),
    stored(3, "clock tower marker switch", Age, 2, 0),
    stored(4, "dock marker switch", Age, 2, 0),
    stored(5, "pool marker switch", Age, 2, 0),
    stored(6, "gears marker switch", Age, 2, 0),
    stored(7, "generator marker switch", Age, 2, 0),
    stored(8, "observatory marker switch", Age, 2, 0),
    stored(9, "rocket marker switch", Age, 2, 0),
    stored(10, "ship afloat", Progress, 2, 0),
    stored(11, "cabin door open", Card, 2, 0),
    stored(12, "clock tower bridge raised", Age, 2, 0),
    computed(13, "tower at a recognised position", 2, 0),
    computed(14, "tower key plaque", 5, 0),
    computed(15, "tower window view", 7, 0),
    computed(16, "tower ladder-top view", 3, 0),
    parameter(17, "fireplace row 1"),
    parameter(18, "fireplace row 2"),
    parameter(19, "fireplace row 3"),
    parameter(20, "fireplace row 4"),
    parameter(21, "fireplace row 5"),
    parameter(22, "fireplace row 6"),
    computed(23, "fireplace pattern right", 2, 0),
    computed(24, "blue fireplace page present", 2, 1),
    computed(25, "red fireplace page present", 2, 1),
    computed(26, "courtyard box 1", 3, 0),
    computed(27, "courtyard box 2", 3, 0),
    computed(28, "courtyard box 3", 3, 0),
    computed(29, "courtyard box 4", 3, 0),
    computed(30, "courtyard box 5", 3, 0),
    computed(31, "courtyard box 6", 3, 0),
    computed(32, "courtyard box 7", 3, 0),
    computed(33, "courtyard box 8", 3, 0),
    computed(34, "imager recording sound", 3, 2),
    computed(35, "imager left digit", 10, 5),
    computed(36, "imager right digit", 10, 6),
    computed(37, "clock wheels picture", 9, 0),
    stored(40, "clock tower gears open", Progress, 2, 0),
    stored(41, "dock vault", Card, 3, 0),
    computed(43, "clock tower time", 144, 0),
    computed(44, "rocket power", 3, 0),
    computed(45, "imager showing the water", 2, 1),
    computed(46, "red book page count", 7, 0),
    computed(47, "blue book page count", 7, 0),
    computed(48, "dock switch against the ship", 3, 0),
    computed(49, "generator running", 2, 0),
    computed(51, "imager picture", 5, 2),
    computed(52, "generator button 1", 2, 0),
    computed(53, "generator button 2", 2, 0),
    computed(54, "generator button 3", 2, 0),
    computed(55, "generator button 4", 2, 0),
    computed(56, "generator button 5", 2, 0),
    computed(57, "generator button 6", 2, 0),
    computed(58, "generator button 7", 2, 0),
    computed(59, "generator button 8", 2, 0),
    computed(60, "generator button 9", 2, 0),
    computed(61, "generator button 10", 2, 0),
    computed(62, "generator dial tens", 10, 0),
    computed(63, "generator dial units", 10, 0),
    computed(64, "rocket dial tens", 10, 0),
    computed(65, "rocket dial units", 10, 0),
    constant(66, "generator lights", 0),
    stored(67, "safe dial left", Card, 10, 0),
    stored(68, "safe dial middle", Card, 10, 0),
    stored(69, "safe dial right", Card, 10, 0),
    stored(70, "match", Visit, 3, 2),
    stored(71, "observatory lights", Age, 2, 1),
    stored(72, "tree position", Age, 13, 0),
    computed(73, "observatory month", 12, 0),
    computed(74, "observatory day tens", 11, 10),
    computed(75, "observatory day units", 10, 1),
    computed(76, "observatory year thousands", 11, 10),
    computed(77, "observatory year hundreds", 11, 10),
    computed(78, "observatory year tens", 11, 10),
    computed(79, "observatory year units", 10, 0),
    computed(80, "observatory hour tens", 11, 1),
    computed(81, "observatory hour units", 10, 2),
    computed(82, "observatory minute tens", 10, 0),
    computed(83, "observatory minute units", 10, 0),
    computed(88, "observatory afternoon", 2, 0),
    constant(89, "observatory slider image", 1),
    constant(91, "observatory slider image", 1),
    constant(92, "observatory slider image", 1),
    computed(93, "generator-side breaker tripped", 2, 0),
    computed(94, "rocket-side breaker tripped", 2, 0),
    computed(95, "way out of the tree", 3, 0),
    computed(96, "generator needle", 25, 0),
    computed(97, "rocket needle", 25, 0),
    stored(98, "pilot light lit", Progress, 2, 0),
    computed(99, "gas valve picture", 6, 0),
    parameter(100, "red book"),
    parameter(101, "blue book"),
    computed(102, "red library page present", 2, 1),
    computed(103, "blue library page present", 2, 1),
    constant(300, "rocket slider image", 1),
    constant(301, "piano key image", 0),
    stored(302, "green book opened before", Age, 2, 0),
    stored(303, "bookcase just moved", Card, 2, 0),
    stored(304, "tower map drawn", Card, 2, 0),
    computed(305, "boiler lit", 2, 0),
    computed(306, "boiler sound", 28, 0),
    computed(307, "boiler fully pressurised", 2, 0),
    stored(308, "safe handle down", Card, 2, 0),
    stored(309, "tree stopped", Card, 2, 0),
    stored(310, "imager erase step", Card, 12, 0),
    stored(1100, "tower position", Age, 360, 0),
    stored(1101, "fireplace row 1 buttons", Card, 256, 0),
    stored(1102, "fireplace row 2 buttons", Card, 256, 0),
    stored(1103, "fireplace row 3 buttons", Card, 256, 0),
    stored(1104, "fireplace row 4 buttons", Card, 256, 0),
    stored(1105, "fireplace row 5 buttons", Card, 256, 0),
    stored(1106, "fireplace row 6 buttons", Card, 256, 0),
    stored(1107, "courtyard boxes open", Age, 256, 0),
    stored(1108, "imager selection", Age, 100, 67),
    stored(1109, "imager on", Age, 2, 1),
    stored(1110, "imager recordings erased", Age, 16, 0),
    stored(1111, "clock hour", Age, 12, 0),
    stored(1112, "clock minute", Age, 12, 0),
    stored(1113, "clock top gear", Card, 3, 0),
    stored(1114, "clock middle gear", Card, 3, 0),
    stored(1115, "clock bottom gear", Card, 3, 0),
    stored(1116, "clock weight", Card, 10, 0),
    stored(1118, "gas valve", Age, 26, 0),
    stored(1119, "generator buttons", Age, 1024, 0),
    stored(1120, "tripped breaker", Age, 3, 0),
    stored(1121, "rocket slider 1", Card, 36, 35),
    stored(1122, "rocket slider 2", Card, 36, 35),
    stored(1123, "rocket slider 3", Card, 36, 35),
    stored(1124, "rocket slider 4", Card, 36, 35),
    stored(1125, "rocket slider 5", Card, 36, 35),
    stored(1126, "observatory month setting", Card, 12, 0),
    stored(1127, "observatory day setting", Card, 32, 1),
    stored(1128, "observatory year setting", Card, 10000, 0),
    stored(1129, "observatory time setting", Card, 1440, 0),
    stored(1130, "book page", Card, 150, 0),
    stored(1131, "generator voltage", Age, 100, 0),
    stored(1132, "rocket powered", Progress, 2, 0),
    stored(1133, "rocket sliders at their notes", Card, 32, 0),
    stored(1134, "observatory year's thousands", Card, 10, 0),
    stored(1135, "observatory year's hundreds", Card, 10, 0),
    stored(1136, "observatory hour", Card, 24, 0),
    stored(1137, "observatory minute", Card, 60, 0),
    stored(1138, "observatory sky shown", Card, 4, 0),
    stored(1139, "observatory parts at the clues' dates", Card, 256, 2),
    computed(1142, "observatory viewer picture", 8, 4),
    computed(1143, "fireplace row 1 button 1 down", 2, 0),
    computed(1144, "fireplace row 1 button 2 down", 2, 0),
    computed(1145, "fireplace row 1 button 3 down", 2, 0),
    computed(1146, "fireplace row 1 button 4 down", 2, 0),
    computed(1147, "fireplace row 1 button 5 down", 2, 0),
    computed(1148, "fireplace row 1 button 6 down", 2, 0),
    computed(1149, "fireplace row 1 button 7 down", 2, 0),
    computed(1150, "fireplace row 1 button 8 down", 2, 0),
    computed(1151, "fireplace row 2 button 1 down", 2, 0),
    computed(1152, "fireplace row 2 button 2 down", 2, 0),
    computed(1153, "fireplace row 2 button 3 down", 2, 0),
    computed(1154, "fireplace row 2 button 4 down", 2, 0),
    computed(1155, "fireplace row 2 button 5 down", 2, 0),
    computed(1156, "fireplace row 2 button 6 down", 2, 0),
    computed(1157, "fireplace row 2 button 7 down", 2, 0),
    computed(1158, "fireplace row 2 button 8 down", 2, 0),
    computed(1159, "fireplace row 3 button 1 down", 2, 0),
    computed(1160, "fireplace row 3 button 2 down", 2, 0),
    computed(1161, "fireplace row 3 button 3 down", 2, 0),
    computed(1162, "fireplace row 3 button 4 down", 2, 0),
    computed(1163, "fireplace row 3 button 5 down", 2, 0),
    computed(1164, "fireplace row 3 button 6 down", 2, 0),
    computed(1165, "fireplace row 3 button 7 down", 2, 0),
    computed(1166, "fireplace row 3 button 8 down", 2, 0),
    computed(1167, "fireplace row 4 button 1 down", 2, 0),
    computed(1168, "fireplace row 4 button 2 down", 2, 0),
    computed(1169, "fireplace row 4 button 3 down", 2, 0),
    computed(1170, "fireplace row 4 button 4 down", 2, 0),
    computed(1171, "fireplace row 4 button 5 down", 2, 0),
    computed(1172, "fireplace row 4 button 6 down", 2, 0),
    computed(1173, "fireplace row 4 button 7 down", 2, 0),
    computed(1174, "fireplace row 4 button 8 down", 2, 0),
    computed(1175, "fireplace row 5 button 1 down", 2, 0),
    computed(1176, "fireplace row 5 button 2 down", 2, 0),
    computed(1177, "fireplace row 5 button 3 down", 2, 0),
    computed(1178, "fireplace row 5 button 4 down", 2, 0),
    computed(1179, "fireplace row 5 button 5 down", 2, 0),
    computed(1180, "fireplace row 5 button 6 down", 2, 0),
    computed(1181, "fireplace row 5 button 7 down", 2, 0),
    computed(1182, "fireplace row 5 button 8 down", 2, 0),
    computed(1183, "fireplace row 6 button 1 down", 2, 0),
    computed(1184, "fireplace row 6 button 2 down", 2, 0),
    computed(1185, "fireplace row 6 button 3 down", 2, 0),
    computed(1186, "fireplace row 6 button 4 down", 2, 0),
    computed(1187, "fireplace row 6 button 5 down", 2, 0),
    computed(1188, "fireplace row 6 button 6 down", 2, 0),
    computed(1189, "fireplace row 6 button 7 down", 2, 0),
    computed(1190, "fireplace row 6 button 8 down", 2, 0),
    stored(1191, "fireplace rows at the pattern", Card, 64, 0),
    stored(1193, "observatory year's tens", Card, 10, 0),
    stored(1194, "observatory year's units", Card, 10, 0),
    stored(
        1195,
        "observatory year's digits at the clues' dates",
        Card,
        256,
        32,
    ),
    computed(1196, "clock face at the hour", 144, 0),
    computed(1197, "clock face at the minute", 144, 0),
];

/// Channelwood (`channel`).
const CHANNELWOOD: &[Variable] = &[
    constant(0, "lever and handle images", 0),
    stored(1, "pump bridge raised", Age, 2, 0),
    stored(2, "first elevator up", Age, 2, 0),
    computed(3, "water to the second elevator", 2, 0),
    computed(4, "water to the book room elevator", 2, 0),
    stored(5, "spiral stair lower door open", Age, 2, 0),
    stored(6, "pipe bridge extended", Age, 2, 0),
    computed(7, "water to the pump", 2, 0),
    stored(8, "tank valve open", Age, 2, 0),
    stored(9, "pipe valve 1", Age, 2, 0),
    stored(10, "pipe valve 2", Age, 2, 0),
    stored(11, "pipe valve 3", Age, 2, 0),
    stored(12, "pipe valve 4", Age, 2, 0),
    stored(13, "pipe valve 5", Age, 2, 0),
    stored(14, "pipe valve 6", Age, 2, 0),
    computed(15, "water to the first elevator", 2, 0),
    stored(16, "spiral stair upper door open", Age, 2, 0),
    stored(17, "holoprojector selection", Age, 4, 0),
    stored(18, "Sirrus's bed drawer open", Card, 2, 0),
    computed(19, "tank valve sound", 2, 0),
    computed(20, "water sound 1", 2, 0),
    computed(21, "water sound 2", 2, 0),
    computed(22, "water sound 3", 2, 0),
    computed(23, "water sound 4", 2, 0),
    computed(24, "water sound 5", 2, 0),
    computed(25, "water sound 6", 2, 0),
    computed(26, "water sound 7", 2, 0),
    computed(27, "water sound 8", 2, 0),
    computed(28, "water sound 9", 2, 0),
    computed(29, "water sound 10", 2, 0),
    stored(30, "door on this card open", Card, 2, 0),
    computed(31, "pipe fork sound", 3, 0),
    computed(32, "book room pipe sound", 3, 0),
    computed(33, "spiral stair upper door picture", 3, 0),
    computed(102, "red page and drawer", 3, 0),
    computed(103, "blue page present", 2, 1),
];

/// Mechanical (`mechan`).
const MECHANICAL: &[Variable] = &[
    stored(0, "Achenar's throne panel open", Age, 2, 0),
    stored(1, "Sirrus's throne panel open", Age, 2, 0),
    computed(2, "Achenar's crate and blue page", 4, 0),
    stored(3, "Achenar's crate open", Age, 2, 0),
    stored(4, "staircase to the Myst book open", Visit, 2, 0),
    stored(5, "fortress direction", Visit, 4, 0),
    computed(6, "fortress shows the big cog", 2, 1),
    computed(7, "elevator door open", 2, 0),
    stored(10, "fortress staircase", Age, 2, 0),
    stored(11, "elevator rotation", Age, 10, 0),
    computed(12, "elevator cog picture", 6, 5),
    stored(13, "elevator floor", Visit, 3, 0),
    stored(14, "elevator going down", Visit, 3, 0),
    computed(15, "code lock result", 3, 2),
    stored(16, "code lock shape 1", Card, 10, 0),
    stored(17, "code lock shape 2", Card, 10, 0),
    stored(18, "code lock shape 3", Card, 10, 0),
    stored(19, "code lock shape 4", Card, 10, 0),
    computed(20, "yellow crystal lit", 2, 0),
    computed(21, "green crystal lit", 2, 0),
    computed(22, "red crystal lit", 2, 0),
    stored(23, "player in the elevator cabin", Card, 2, 0),
    computed(102, "red page present", 2, 1),
    computed(103, "blue page present", 2, 1),
    stored(1100, "crystal lit", Card, 4, 0),
];

/// Selenitic (`selen`).
const SELENITIC: &[Variable] = &[
    stored(0, "wind emitter on", Age, 2, 0),
    stored(1, "volcano emitter on", Age, 2, 0),
    stored(2, "clock emitter on", Age, 2, 0),
    stored(3, "water emitter on", Age, 2, 0),
    stored(4, "crystal emitter on", Age, 2, 0),
    stored(5, "receiver hatch open", Age, 2, 0),
    stored(6, "tunnel lights on", Age, 2, 0),
    computed(7, "maze runner display", 4, 0),
    constant(8, "receiver viewer", 0),
    computed(9, "receiver source 1 selected", 2, 1),
    computed(10, "receiver source 2 selected", 2, 0),
    computed(11, "receiver source 3 selected", 2, 0),
    computed(12, "receiver source 4 selected", 2, 0),
    computed(13, "receiver source 5 selected", 2, 0),
    computed(14, "receiver angle thousands", 10, 0),
    computed(15, "receiver angle hundreds", 10, 0),
    computed(16, "receiver angle tens", 10, 0),
    computed(17, "receiver angle units", 10, 0),
    constant(18, "receiver right arrow light", 0),
    constant(19, "receiver left arrow light", 0),
    Variable {
        number: 20,
        name: "sound lock slider 1",
        kind: Kind::StoredReadsAs(Card, 1),
        values: 10,
        initial: 0,
    },
    Variable {
        number: 21,
        name: "sound lock slider 2",
        kind: Kind::StoredReadsAs(Card, 1),
        values: 10,
        initial: 0,
    },
    Variable {
        number: 22,
        name: "sound lock slider 3",
        kind: Kind::StoredReadsAs(Card, 1),
        values: 10,
        initial: 0,
    },
    Variable {
        number: 23,
        name: "sound lock slider 4",
        kind: Kind::StoredReadsAs(Card, 1),
        values: 10,
        initial: 0,
    },
    Variable {
        number: 24,
        name: "sound lock slider 5",
        kind: Kind::StoredReadsAs(Card, 1),
        values: 10,
        initial: 0,
    },
    computed(25, "maze runner direction", 9, 8),
    stored(26, "receiver sigma pressed", Card, 2, 0),
    constant(27, "maze runner hint light", 0),
    constant(28, "sound lock button light", 0),
    constant(29, "maze runner door picture", 0),
    stored(30, "maze runner door open", Visit, 2, 0),
    computed(31, "maze runner forward allowed", 2, 1),
    computed(32, "maze runner turning allowed", 2, 0),
    computed(33, "maze runner back allowed", 2, 0),
    computed(102, "red page present", 2, 1),
    computed(103, "blue page present", 2, 1),
    stored(1100, "maze runner position", Visit, 290, 288),
    stored(1101, "receiver source", Card, 5, 0),
    stored(1102, "receiver angle, source 1", Card, 3600, 0),
    stored(1103, "receiver angle, source 2", Card, 3600, 0),
    stored(1104, "receiver angle, source 3", Card, 3600, 0),
    stored(1105, "receiver angle, source 4", Card, 3600, 0),
    stored(1106, "receiver angle, source 5", Card, 3600, 0),
    computed(1107, "receiver angle thousands, source 1", 10, 0),
    computed(1108, "receiver angle hundreds, source 1", 10, 0),
    computed(1109, "receiver angle tens, source 1", 10, 0),
    computed(1110, "receiver angle units, source 1", 10, 0),
    computed(1111, "receiver angle thousands, source 2", 10, 0),
    computed(1112, "receiver angle hundreds, source 2", 10, 0),
    computed(1113, "receiver angle tens, source 2", 10, 0),
    computed(1114, "receiver angle units, source 2", 10, 0),
    computed(1115, "receiver angle thousands, source 3", 10, 0),
    computed(1116, "receiver angle hundreds, source 3", 10, 0),
    computed(1117, "receiver angle tens, source 3", 10, 0),
    computed(1118, "receiver angle units, source 3", 10, 0),
    computed(1119, "receiver angle thousands, source 4", 10, 0),
    computed(1120, "receiver angle hundreds, source 4", 10, 0),
    computed(1121, "receiver angle tens, source 4", 10, 0),
    computed(1122, "receiver angle units, source 4", 10, 0),
    computed(1123, "receiver angle thousands, source 5", 10, 0),
    computed(1124, "receiver angle hundreds, source 5", 10, 0),
    computed(1125, "receiver angle tens, source 5", 10, 0),
    computed(1126, "receiver angle units, source 5", 10, 0),
    computed(1127, "receiver right arrow light, source 1", 3, 0),
    computed(1128, "receiver left arrow light, source 1", 3, 0),
    computed(1129, "receiver right arrow light, source 2", 3, 0),
    computed(1130, "receiver left arrow light, source 2", 3, 0),
    computed(1131, "receiver right arrow light, source 3", 3, 0),
    computed(1132, "receiver left arrow light, source 3", 3, 0),
    computed(1133, "receiver right arrow light, source 4", 3, 0),
    computed(1134, "receiver left arrow light, source 4", 3, 0),
    computed(1135, "receiver right arrow light, source 5", 3, 0),
    computed(1136, "receiver left arrow light, source 5", 3, 0),
    stored(1137, "sound lock sliders at the answer", Card, 32, 4),
];

/// Stoneship (`stone`).
const STONESHIP: &[Variable] = &[
    computed(0, "lighthouse drained", 2, 0),
    computed(1, "brothers' tunnels drained", 2, 0),
    computed(2, "ship cabin tunnel drained", 2, 0),
    computed(3, "chest floating", 2, 0),
    computed(4, "lighthouse picture", 3, 0),
    stored(5, "trapdoor", Age, 3, 2),
    stored(6, "chest valve open", Age, 2, 0),
    stored(7, "chest open", Card, 2, 0),
    stored(8, "key position", Age, 3, 0),
    stored(10, "chest full of water", Age, 2, 1),
    computed(11, "key picture", 4, 0),
    computed(12, "trapdoor can be unlocked", 2, 0),
    computed(13, "brothers' tunnels picture", 4, 0),
    stored(14, "power", Visit, 3, 0),
    stored(15, "tunnel side door open", Age, 2, 0),
    stored(16, "ship chamber light on", Visit, 2, 0),
    stored(17, "Sirrus's bottle drawer open", Card, 2, 0),
    stored(18, "brother's room door open", Card, 2, 0),
    computed(19, "brother's room door picture", 3, 0),
    stored(20, "Myst book on the cabin table", Visit, 2, 0),
    stored(21, "drawer open", Card, 8, 0),
    constant(22, "drawer image", 0),
    constant(23, "drawer image", 0),
    constant(24, "drawer image", 0),
    constant(26, "drawer image", 0),
    constant(27, "drawer image", 0),
    constant(28, "telescope image", 0),
    stored(29, "hologram on", Card, 2, 0),
    computed(30, "compass tunnel light", 3, 2),
    computed(31, "battery light", 2, 0),
    constant(32, "battery meter image", 0),
    computed(33, "compass tunnel side door picture", 3, 0),
    stored(34, "torn-note drawer shut", Visit, 2, 1),
    computed(35, "bottom drawer and red page", 3, 2),
    computed(36, "ship chamber door picture", 3, 0),
    computed(102, "red page present", 2, 1),
    computed(103, "blue page present", 2, 1),
    stored(1100, "pump", Age, 4, 0),
];

/// D'ni (`dunny`).
const DNI: &[Variable] = &[
    computed(0, "Atrus gone from the desk", 2, 0),
    computed(1, "Myst book on the desk", 3, 0),
    computed(2, "arrival music", 3, 0),
    stored(1100, "Atrus not seen yet", Visit, 2, 1),
];

/// The intro (`intro`).
const INTRO: &[Variable] = &[computed(0, "age to link to", 8, 7)];

/// The credits (`credits`).
const CREDITS: &[Variable] = &[
    stored(0, "credit slide", Card, 7, 0),
    computed(1, "ending music", 2, 1),
];

#[cfg(test)]
mod tests {
    use super::*;

    const TABLES: [&str; 8] = [
        "myst", "channel", "mechan", "selen", "stone", "dunny", "intro", "credits",
    ];

    fn every_table() -> impl Iterator<Item = (&'static str, &'static [Variable])> {
        TABLES
            .into_iter()
            .map(|t| (t, catalogue(t).unwrap()))
            .chain([("global", GLOBAL)])
    }

    #[test]
    fn numbers_are_sorted_unique_and_in_their_range() {
        for (name, table) in every_table() {
            assert!(
                table.windows(2).all(|w| w[0].number < w[1].number),
                "{name}: numbers not sorted or repeated"
            );
            for v in table {
                let global = name == "global";
                if v.number >= SYNTHETIC {
                    let base = if global { SYNTHETIC } else { SYNTHETIC + 100 };
                    assert!(v.number >= base, "{name} {}: synthetic too low", v.number);
                    let computed = v.kind == Kind::Computed;
                    assert!(
                        v.life().is_some() || global || computed,
                        "{name} {}",
                        v.number
                    );
                }
            }
        }
    }

    #[test]
    fn no_age_repeats_a_global_number() {
        for (name, table) in every_table().filter(|(n, _)| *n != "global") {
            for v in table {
                assert!(
                    GLOBAL.iter().all(|g| g.number != v.number),
                    "{name} {} is global",
                    v.number
                );
            }
        }
    }

    #[test]
    fn initial_values_are_in_range() {
        for (name, table) in every_table() {
            for v in table {
                match v.kind {
                    Kind::Parameter => assert_eq!((v.values, v.initial), (0, 0)),
                    Kind::Constant(c) => assert_eq!(v.initial, c, "{name} {}", v.number),
                    _ => assert!(
                        v.values >= 2 && v.initial < v.values,
                        "{name} {}: {} of {}",
                        v.number,
                        v.initial,
                        v.values
                    ),
                }
            }
        }
    }

    #[test]
    fn bits_fit_the_values() {
        let bits = |values| stored(0, "", Age, values, 0).bits();
        assert_eq!(bits(2), 1);
        assert_eq!(bits(3), 2);
        assert_eq!(bits(4), 2);
        assert_eq!(bits(5), 3);
        assert_eq!(bits(256), 8);
        assert_eq!(bits(1000), 10);
        assert_eq!(computed(0, "", 144, 0).bits(), 0);
        assert_eq!(constant(0, "", 1).bits(), 0);
        let b = Bits::of(&[
            stored(0, "", Progress, 2, 0),
            stored(1, "", Age, 4, 0),
            stored(2, "", Visit, 8, 0),
            stored(3, "", Card, 16, 0),
            computed(4, "", 100, 0),
        ]);
        assert_eq!(
            (b.progress, b.age, b.visit, b.card, b.total()),
            (1, 2, 3, 4, 10)
        );
    }

    #[test]
    fn lookup_falls_back_to_the_global_table() {
        assert_eq!(lookup("myst", 10).unwrap().name, "ship afloat");
        assert_eq!(lookup("stone", 106).unwrap().name, "ending");
        assert_eq!(lookup("selen", 105).unwrap().name, "card scratch");
        assert!(lookup("myst", 50).is_none());
        assert!(lookup("help", 0).is_none());
    }
}
