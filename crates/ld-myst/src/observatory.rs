//! Myst Island's observatory as the disc carries it. In the game the observatory's
//! panel (card 4500) sets a date and a time, month, day, year and minute of the day,
//! each with a slider and two buttons held to step it back or on, and shows them in
//! lit digits below; its go button shows, in the viewer, the part of the sky the date
//! and time point at.
//!
//! On the disc the setting is kept in six parts, as its digits show them: the month,
//! the day, the year's centuries and its years within the century, the hour and the
//! minute. Each part has a close-up, a copy of the panel's card that draws only that
//! part's digits, where the buttons above and below its column step it back and on by
//! one, and the upper and lower halves of its column's slider by ten, stopping at the
//! ends. A button over each part's digits shows its close-up from every card of the
//! panel; on the panel's card each column's slider and buttons show the close-up of the
//! column's first part, and the go button works there only, so that a close-up has
//! few enough buttons for a menu. The panel's card draws the digits at rest. The
//! viewer, drawn on the panel's card only, shows the sky of the date play starts at, which the panel
//! opens on, until the go button is pressed; then the sky of the date the clues name
//! that the setting is at, or the start date's at any other. So that the go button
//! reads a flag for each part rather than the setting, each step keeps which of the
//! clues' dates its part is at, if any. The dates and the engine's way of
//! placing the sky in the viewer are here as plain facts. `docs/puzzles.md` (Myst
//! Island: the observatory) describes the design.

use ld_mohawk::{Action, Opcode, Rect, ScriptEntry};

use crate::actions::{Band, Case, ControlButton, When, Write};
use crate::clock::one;
use crate::handlers::{control_handlers, control_words};
use crate::{Hotspot, Stack};

/// The observatory's panel.
pub(crate) const PANEL: u16 = 4500;

/// The lights, whose state picks the card's picture and the sky's image.
pub(crate) const LIGHTS: u16 = 71;
/// The sky shown in the viewer, catalogue number 1138: 0 the start date's, then one for
/// each of [`CLUES`]. Not the engine's, which places its viewer by the date.
pub(crate) const VIEW: u16 = 1138;
const VIEWS: u16 = 4;
/// For each of the setting's parts, the date of [`CLUES`] it is at, catalogue number
/// 1139: a digit in base [`FLAGS`] for each part, the month's the lowest, 0 for none
/// and `k` for the `k`th clue's date. Not the engine's: each part's steps keep its
/// digit, so that the go button reads a flag for each part rather than the six parts
/// together.
pub(crate) const AT_CLUES: u16 = 1139;
/// Whether the year's centuries are 0, catalogue number 1192: 1 at first. Not the
/// engine's: the centuries' steps keep it, so that the years' close-up draws the
/// year's tens blank below ten without reading the centuries.
pub(crate) const NO_CENTURIES: u16 = 1192;

/// Whether `card` is the panel's card or a close-up of one of its parts.
pub(crate) fn is_panel(card: u16) -> bool {
    card == PANEL || CLOSE_UPS.contains(&card)
}

/// The place of the centuries in [`PARTS`].
const CENTURIES: usize = 2;

/// The values of a part's digit of [`AT_CLUES`]: none, or one of the clues' dates.
const FLAGS: u16 = 4;
/// The viewer's picture, catalogue number 1142: the lights times [`VIEWS`], plus the
/// sky shown. Not the engine's.
pub(crate) const VIEWER: u16 = 1142;

/// A part of the setting: its catalogue number, its first and last value, the column of
/// the panel that steps it (month, day, year, time) and the numbers of the digits that
/// show it, of which the button that shows its close-up covers the first two.
struct Part {
    number: u16,
    first: u16,
    last: u16,
    column: usize,
    digits: &'static [u16],
}

/// The parts, as the digits show them left to right: the month, the day, the year's
/// centuries and its years within the century, the hour of the day (0 to 23, shown on a
/// twelve-hour clock with a morning or afternoon mark) and the minute.
const PARTS: [Part; 6] = [
    part(1126, 0, 11, 0, &[73]),
    part(1127, 1, 31, 1, &[74, 75]),
    part(1134, 0, 99, 2, &[76, 77]),
    part(1135, 0, 99, 2, &[78, 79]),
    part(1136, 0, 23, 3, &[80, 81, 88]),
    part(1137, 0, 59, 3, &[82, 83]),
];

const fn part(number: u16, first: u16, last: u16, column: usize, digits: &'static [u16]) -> Part {
    Part {
        number,
        first,
        last,
        column,
        digits,
    }
}

/// The setting's parts' catalogue numbers, for the formulas of their digits.
pub(crate) const MONTH: u16 = PARTS[0].number;
pub(crate) const DAY: u16 = PARTS[1].number;
pub(crate) const CENTURY: u16 = PARTS[2].number;
pub(crate) const YEARS: u16 = PARTS[3].number;
pub(crate) const HOUR: u16 = PARTS[4].number;
pub(crate) const MINUTE: u16 = PARTS[5].number;

/// The close-ups of the parts, in the order of [`PARTS`]: copies of the panel's card,
/// numbered as the card followed by the part's place.
pub(crate) const CLOSE_UPS: [u16; 6] = [45000, 45001, 45002, 45003, 45004, 45005];

/// The step of the halves of a slider.
const LONG_STEP: u16 = 10;

/// A date and time: month from 0, day, year, hour of the day and minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Date {
    month: u16,
    day: u16,
    year: u16,
    hour: u16,
    minute: u16,
}

const fn date(month: u16, day: u16, year: u16, hour: u16, minute: u16) -> Date {
    Date {
        month,
        day,
        year,
        hour,
        minute,
    }
}

/// The date play starts at, which the panel opens on.
const START: Date = date(0, 1, 0, 0, 0);
/// The dates the game's clues name, each showing a constellation.
const CLUES: [Date; 3] = [
    date(9, 11, 1984, 10, 4),
    date(0, 17, 1207, 5, 46),
    date(10, 23, 9791, 18, 57),
];

impl Date {
    /// The values of [`PARTS`] at the date.
    fn parts(self) -> [u16; 6] {
        [
            self.month,
            self.day,
            self.year / 100,
            self.year % 100,
            self.hour,
            self.minute,
        ]
    }

    /// The part of the sky's image the engine shows in the viewer for the date: the
    /// left column and the top row, in the image's rows from the top. The engine
    /// moves the viewer across the image by the minute of the day and down it by the
    /// year, the month and the day, both going round after 407 pixels.
    fn window(self) -> (u16, u16) {
        let minutes = u32::from(self.hour) * 60 + u32::from(self.minute);
        let down = 250 * u32::from(self.year)
            + 65 * (u32::from(self.month) + 1)
            + 20 * u32::from(self.day);
        let wrap = |n: u32| u16::try_from(n % 407).unwrap_or(0);
        (wrap(minutes * 7 / 25), wrap(down))
    }
}

/// The size of the viewer, and the height of the sky's image, in pixels.
const VIEWER_SIZE: (u16, u16) = (105, 106);
const SKY_HEIGHT: u16 = 512;

/// The handlers of the panel's controls, by column (month, day, year, time): the
/// buttons above, which step back, and below, which step on, by their mouse-down, drag
/// and mouse-up handlers; and the sliders.
const BACK: [[u16; 3]; 4] = [
    [129, 193, 194],
    [131, 193, 194],
    [196, 193, 194],
    [192, 193, 194],
];
const ON: [[u16; 3]; 4] = [
    [130, 193, 194],
    [132, 193, 194],
    [197, 193, 194],
    [195, 193, 194],
];
const SLIDERS: [[u16; 3]; 4] = [
    [170, 134, 171],
    [172, 135, 173],
    [174, 136, 175],
    [176, 137, 177],
];

/// The go button's handler, and the panel's `INIT` handler, which places the sliders
/// and the viewer by the setting and blinks the go button while the setting differs
/// from the sky shown.
pub(crate) const GO: u16 = 133;
pub(crate) const PANEL_INIT: u16 = 214;

/// Whether the handlers are those of one of the panel's controls.
pub(crate) fn is_control(handlers: [u16; 3]) -> bool {
    [BACK, ON, SLIDERS].iter().any(|c| c.contains(&handlers))
}

/// The buttons of the panel's control with `handlers` on `card`. On the close-up of a
/// part of its column, the buttons above and below step the part back and on by one,
/// and the upper and lower halves of the slider by ten, stopping at its ends, each
/// keeping how many parts are at each clue's date. On the panel's card each control
/// shows the close-up of its column's first part; on the close-ups the other columns'
/// controls do nothing, so that a close-up has few enough buttons for a menu. `None`
/// for any other control.
pub(crate) fn control_buttons(card: u16, handlers: [u16; 3]) -> Option<Vec<ControlButton>> {
    let (column, step) = if let Some(c) = BACK.iter().position(|&h| h == handlers) {
        (c, Some(-1))
    } else if let Some(c) = ON.iter().position(|&h| h == handlers) {
        (c, Some(1))
    } else {
        (SLIDERS.iter().position(|&h| h == handlers)?, None)
    };
    let close_up = CLOSE_UPS.iter().position(|&c| c == card);
    let own = close_up.filter(|&p| PARTS[p].column == column);
    let long = i32::from(LONG_STEP);
    Some(match (own, step) {
        (Some(place), Some(step)) => vec![ControlButton {
            band: Band::WHOLE,
            cases: step_cases(place, step),
        }],
        (Some(place), None) => [-long, long]
            .into_iter()
            .zip(0..)
            .map(|(step, index)| ControlButton {
                band: Band { index, of: 2 },
                cases: step_cases(place, step),
            })
            .collect(),
        (None, _) if close_up.is_some() => Vec::new(),
        (None, _) => {
            let first = PARTS.iter().position(|p| p.column == column)?;
            vec![ControlButton {
                band: Band::WHOLE,
                cases: vec![Case {
                    when: Vec::new(),
                    writes: Vec::new(),
                    to: Some(CLOSE_UPS[first]),
                }],
            }]
        }
    })
}

/// The steps of the part at `place` by `step`, stopping at its ends, one case for each
/// change to its digit of [`AT_CLUES`]: the part's step is the same from almost
/// every value, so that the steps make few buttons, and stops at the top by itself and
/// at the bottom too where the part starts at 0. No case where the part is at the end
/// it would step past.
fn step_cases(place: usize, step: i32) -> Vec<Case> {
    let part = &PARTS[place];
    let clues: Vec<u16> = CLUES.iter().map(|d| d.parts()[place]).collect();
    let (first, last) = (i32::from(part.first), i32::from(part.last));
    let by = u16::try_from(step.unsigned_abs()).unwrap_or(1);
    let mut cases: Vec<Case> = Vec::new();
    for value in part.first..=part.last {
        let after = (i32::from(value) + step).clamp(first, last);
        let after = u16::try_from(after).unwrap_or(value);
        if after == value {
            continue;
        }
        let mut writes = vec![if step > 0 {
            Write::Add(part.number, by)
        } else if value - after == by || after == 0 {
            Write::Subtract(part.number, by)
        } else {
            Write::Set(part.number, after)
        }];
        if place == CENTURIES && (value == 0) != (after == 0) {
            writes.push(Write::Set(NO_CENTURIES, u16::from(after == 0)));
        }
        let digit = FLAGS.pow(u32::try_from(place).unwrap_or(0));
        let (was, is) = (flag(&clues, value), flag(&clues, after));
        if is > was {
            writes.push(Write::Add(AT_CLUES, (is - was) * digit));
        } else if was > is {
            writes.push(Write::Subtract(AT_CLUES, (was - is) * digit));
        }
        match cases.iter_mut().find(|c| c.writes == writes) {
            Some(case) => {
                case.when[0].1.insert(value);
            }
            None => cases.push(Case::new(vec![(part.number, one(value))], writes)),
        }
    }
    cases
}

/// A part's digit of [`AT_CLUES`] at `value`, the part being at `clues` at the clues'
/// dates: the clue's place from 1, or 0 for none.
fn flag(clues: &[u16], value: u16) -> u16 {
    clues
        .iter()
        .position(|&c| c == value)
        .and_then(|k| u16::try_from(k + 1).ok())
        .unwrap_or(0)
}

/// [`AT_CLUES`] with every part at the `k`th clue's date (from 1).
fn all_at(k: u16) -> u16 {
    (0..PARTS.len()).fold(0, |flags, _| flags * FLAGS + k)
}

/// The go button: the viewer shows the sky of the clue's date the setting is at, or the
/// start date's at any other.
pub(crate) fn go_cases() -> Vec<Case> {
    let views = u16::try_from(CLUES.len()).unwrap_or(0);
    let mut cases: Vec<Case> = (1..=views)
        .map(|view| {
            Case::new(
                vec![(AT_CLUES, one(all_at(view)))],
                vec![Write::Set(VIEW, view)],
            )
        })
        .collect();
    let at: Vec<u16> = (1..=views).map(all_at).collect();
    let none: When = vec![(
        AT_CLUES,
        (0..=all_at(FLAGS - 1))
            .filter(|f| !at.contains(f))
            .collect(),
    )];
    cases.push(Case::new(none, vec![Write::Set(VIEW, 0)]));
    cases
}

/// The digits a card of the panel draws at rest: the panel's card all of them, a
/// close-up those of the other parts; `None` for any other card.
pub(crate) fn at_rest(card: u16) -> Option<Vec<u16>> {
    let own = if card == PANEL {
        None
    } else {
        Some(CLOSE_UPS.iter().position(|&c| c == card)?)
    };
    Some(
        PARTS
            .iter()
            .enumerate()
            .filter(|&(i, _)| Some(i) != own)
            .flat_map(|(_, p)| p.digits.iter().copied())
            .collect(),
    )
}

/// A digit's image, blank (10) where `blank` holds and otherwise `digit`.
fn shown(blank: bool, digit: u16) -> u16 {
    if blank { 10 } else { digit }
}

/// The month's image, var 73.
pub(crate) fn month(s: &[u16]) -> u16 {
    s[0]
}

/// The day's tens, var 74: blank below ten.
pub(crate) fn day_tens(s: &[u16]) -> u16 {
    shown(s[0] < 10, s[0] / 10)
}

/// The day's units, var 75.
pub(crate) fn day_units(s: &[u16]) -> u16 {
    s[0] % 10
}

/// The year's thousands, var 76, from the centuries: blank below a thousand.
pub(crate) fn year_thousands(s: &[u16]) -> u16 {
    shown(s[0] < 10, s[0] / 10)
}

/// The year's hundreds, var 77, from the centuries: blank below a hundred.
pub(crate) fn year_hundreds(s: &[u16]) -> u16 {
    shown(s[0] == 0, s[0] % 10)
}

/// The year's tens, var 78, from whether the centuries are 0 ([`NO_CENTURIES`]) and
/// the years: blank below ten.
pub(crate) fn year_tens(s: &[u16]) -> u16 {
    shown(s[0] == 1 && s[1] < 10, s[1] / 10)
}

/// The year's units, var 79, from the years: always shown.
pub(crate) fn year_units(s: &[u16]) -> u16 {
    s[0] % 10
}

/// The hour's tens on the twelve-hour clock, var 80: 1 for 10, 11 and 12, else blank.
pub(crate) fn hour_tens(s: &[u16]) -> u16 {
    shown((1..=9).contains(&(s[0] % 12)), 1)
}

/// The hour's units on the twelve-hour clock, var 81.
pub(crate) fn hour_units(s: &[u16]) -> u16 {
    match s[0] % 12 {
        0 => 2,
        h => h % 10,
    }
}

/// The afternoon mark, var 88.
pub(crate) fn afternoon(s: &[u16]) -> u16 {
    u16::from(s[0] >= 12)
}

/// The minute's tens and units, vars 82 and 83.
pub(crate) fn minute_tens(s: &[u16]) -> u16 {
    s[0] / 10
}

pub(crate) fn minute_units(s: &[u16]) -> u16 {
    s[0] % 10
}

/// The viewer's picture, [`VIEWER`], from the lights and the sky shown.
pub(crate) fn viewer(s: &[u16]) -> u16 {
    s[0] * VIEWS + s[1]
}

/// The image list words of the viewer as the disc draws it on the panel's card: by
/// [`VIEWER`], each of the engine's two images (one by the lights) at the window of
/// each sky; `None` if `rest` is not an image list of two images.
fn viewer_words(rest: &[u16]) -> Option<Vec<u16>> {
    let (&[_, 2, dark, ..], Some(&lit)) = (rest, rest.get(7)) else {
        return None;
    };
    let mut words = vec![VIEWER, 2 * VIEWS];
    let windows: Vec<(u16, u16)> = std::iter::once(START)
        .chain(CLUES)
        .map(Date::window)
        .collect();
    let (width, height) = VIEWER_SIZE;
    for image in [dark, lit] {
        for &(left, top) in &windows {
            // The engine counts an image's rows from the bottom.
            let bottom = SKY_HEIGHT - top;
            words.extend([image, left, bottom - height, left + width, bottom]);
        }
    }
    Some(words)
}

/// The control handlers of a hotspot, if it is a control.
fn handlers_of(hotspot: &Hotspot) -> Option<[u16; 3]> {
    match &hotspot.action {
        Ok(Action::Switch { rest, .. }) => control_handlers(rest),
        _ => None,
    }
}

/// The number of a hotspot's image list, if it is an image switch.
fn list_of(hotspot: &Hotspot) -> Option<u16> {
    match &hotspot.action {
        Ok(Action::Switch { rest, .. }) if hotspot.record.kind == IMAGE_SWITCH => {
            rest.first().copied()
        }
        _ => None,
    }
}

/// A slider's hotspot made to cover its whole track, from the top of its range to the
/// bottom, rather than its knob at the top.
fn cover_track(hotspot: &mut Hotspot) {
    let Ok(Action::Switch { rest, .. }) = &hotspot.action else {
        return;
    };
    let Some((Ok(top), Ok(bottom))) = control_words(rest)
        .and_then(|w| Some((i16::try_from(*w.get(3)?), i16::try_from(*w.get(4)?))))
    else {
        return;
    };
    let rect = &mut hotspot.record.rect;
    let half = (rect.bottom - rect.top) / 2;
    *rect = Rect {
        top: top - half,
        bottom: bottom + half,
        ..*rect
    };
}

/// Whether a hotspot's script calls `handler`.
fn calls(hotspot: &Hotspot, handler: u16) -> bool {
    hotspot.action.as_ref().is_ok_and(|a| {
        a.scripts().iter().any(|s| {
            s.entries
                .iter()
                .any(|e| e.opcode == Opcode::Handler(handler))
        })
    })
}

/// Whether a hotspot leaves the panel: a plain way to a card, or a script that zooms
/// out.
fn leaves(hotspot: &Hotspot) -> bool {
    hotspot.record.go_to_card().is_some()
        || hotspot.action.as_ref().is_ok_and(|a| {
            a.scripts()
                .iter()
                .any(|s| s.entries.iter().any(|e| e.opcode == Opcode::ZoomOut))
        })
}

/// A script entry that shows the panel's card.
fn show_panel() -> ScriptEntry {
    ScriptEntry {
        target: None,
        opcode: Opcode::ChangeCard,
        var: 0,
        args: vec![PANEL, 0],
        tail: None,
    }
}

/// An image switch, by its kind, and the variable word of a switch on no variable.
const IMAGE_SWITCH: u16 = 8;
const NO_VARIABLE: u16 = 0xFFFF;
/// Enabled, and draws its image list, in a hotspot's flags.
const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;

/// `stack` with the close-ups of the observatory's parts, if it has the panel. On every
/// card of the panel a button over each part's digits shows its close-up (but on the
/// part's own); on the panel's card the viewer draws the sky shown; on a close-up the
/// viewer and the go button are left out, and the ways out show the panel's card.
/// `None` if the stack has no panel with its controls.
pub(crate) fn with_close_ups(stack: &Stack) -> Option<Stack> {
    if stack.name != "myst" {
        return None;
    }
    let panel = stack.cards.get(&PANEL)?;
    if !panel
        .hotspots
        .iter()
        .any(|h| handlers_of(h).is_some_and(is_control))
    {
        return None;
    }
    let viewer = panel
        .init
        .iter()
        .flat_map(|s| &s.entries)
        .find(|e| e.opcode == Opcode::Handler(PANEL_INIT))
        .and_then(|e| e.target);
    let cursor = panel
        .hotspots
        .iter()
        .find(|h| handlers_of(h).is_some_and(is_control))
        .and_then(|h| h.cursor.clone());
    let next = panel.hotspots.iter().map(Hotspot::index).max().unwrap_or(0) + 1;
    let copy = |place: Option<usize>| {
        let mut card = panel.clone();
        for hotspot in &mut card.hotspots {
            if handlers_of(hotspot).is_some_and(|h| SLIDERS.contains(&h)) {
                cover_track(hotspot);
            }
            if Some(hotspot.index()) == viewer {
                match place {
                    None => {
                        if let Ok(Action::Switch { rest, .. }) = &mut hotspot.action
                            && let Some(words) = viewer_words(rest)
                        {
                            *rest = words;
                        }
                    }
                    Some(_) => hotspot.record.flags &= !DRAWS_IMAGES,
                }
            } else if place.is_some() && calls(hotspot, GO) {
                // The go button is the panel's card's only, for the close-ups' buttons.
                hotspot.record.flags &= !ENABLED;
            } else if place.is_some() && leaves(hotspot) {
                hotspot.record.destination = 0;
                hotspot.record.kind = 5;
                hotspot.action = Ok(Action::Script(ld_mohawk::Script {
                    entries: vec![show_panel()],
                    trailing: Vec::new(),
                }));
            }
        }
        for (i, part) in PARTS.iter().enumerate() {
            if Some(i) == place {
                continue;
            }
            let covered = &part.digits[..part.digits.len().min(2)];
            let shown: Vec<&Hotspot> = covered
                .iter()
                .filter_map(|&d| panel.hotspots.iter().find(|h| list_of(h) == Some(d)))
                .collect();
            let Some(rect) = shown.iter().map(|h| h.record.rect).reduce(|a, b| Rect {
                left: a.left.min(b.left),
                top: a.top.min(b.top),
                right: a.right.max(b.right),
                bottom: a.bottom.max(b.bottom),
            }) else {
                continue;
            };
            // An image switch on the part with no images, so that every card of the
            // panel names the part, as the game's controls name what they move.
            let shows = ld_mohawk::Script {
                entries: vec![ScriptEntry {
                    args: vec![CLOSE_UPS[i], 0],
                    ..show_panel()
                }],
                trailing: Vec::new(),
            };
            card.hotspots.push(Hotspot {
                record: ld_mohawk::Hotspot {
                    index: next + u16::try_from(i).unwrap_or(0),
                    kind: IMAGE_SWITCH,
                    flags: ENABLED,
                    rect,
                    destination: 0,
                    payload: Vec::new(),
                },
                cursor: cursor.clone(),
                action: Ok(Action::Switch {
                    variable: NO_VARIABLE,
                    branches: vec![Action::Script(shows)],
                    rest: vec![part.number, 0],
                }),
            });
        }
        card
    };
    let mut out = stack.clone();
    out.cards.insert(PANEL, copy(None));
    for (place, &id) in CLOSE_UPS.iter().enumerate() {
        let mut card = copy(Some(place));
        card.id = id;
        out.cards.insert(id, card);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::lookup;

    /// The parts and the flags of [`AT_CLUES`] after the one case of `cases` that holds
    /// at `parts`, the part's step stopping at its ends.
    fn after(cases: &[Case], place: usize, mut parts: [u16; 6], mut flags: u16) -> ([u16; 6], u16) {
        let part = &PARTS[place];
        let holding: Vec<&Case> = cases
            .iter()
            .filter(|c| matches!(c.when.as_slice(), [(n, set)] if *n == part.number && set.contains(&parts[place])))
            .collect();
        let [case] = holding.as_slice() else {
            panic!("{place} {parts:?}")
        };
        for write in &case.writes {
            match *write {
                Write::Subtract(n, by) if n == part.number => {
                    parts[place] = parts[place].saturating_sub(by).max(part.first);
                }
                Write::Add(n, by) if n == part.number => {
                    parts[place] = (parts[place] + by).min(part.last);
                }
                Write::Set(n, value) if n == part.number => parts[place] = value,
                Write::Set(NO_CENTURIES, zero) => {
                    assert_eq!(place, CENTURIES);
                    assert_eq!(zero, u16::from(parts[place] == 0));
                }
                Write::Subtract(AT_CLUES, by) => flags -= by,
                Write::Add(AT_CLUES, by) => flags += by,
                other => panic!("{other:?}"),
            }
        }
        (parts, flags)
    }

    /// [`AT_CLUES`] for `parts`.
    fn flags_at(parts: [u16; 6]) -> u16 {
        (0..6).rev().fold(0, |flags, i| {
            let k = CLUES.iter().position(|d| d.parts()[i] == parts[i]);
            flags * FLAGS + k.map_or(0, |k| u16::try_from(k).unwrap() + 1)
        })
    }

    #[test]
    fn each_step_keeps_the_parts_flags() {
        // Walking each part by ones and tens, on to its last value and back to its
        // first, keeps the flags those of the parts.
        for (place, part) in PARTS.iter().enumerate() {
            let mut parts = START.parts();
            let mut flags = flags_at(parts);
            let walk = [(10, 3), (1, 120), (-10, 4), (-1, 120), (1, 7), (-10, 2)];
            for (step, presses) in walk {
                let cases = step_cases(place, step);
                // A case for each change to the flag: few enough for a menu.
                assert!(cases.len() <= 8, "{place} {step}");
                for _ in 0..presses {
                    let before = parts[place];
                    let want =
                        (i32::from(before) + step).clamp(part.first.into(), part.last.into());
                    if want == i32::from(before) {
                        // At the end: no step.
                        assert!(cases.iter().all(|c| !c.when[0].1.contains(&before)));
                        continue;
                    }
                    (parts, flags) = after(&cases, place, parts, flags);
                    assert_eq!(i32::from(parts[place]), want);
                    assert_eq!(flags, flags_at(parts), "{place} {parts:?}");
                    assert!(parts[place] >= part.first);
                }
            }
        }
    }

    #[test]
    fn the_go_button_shows_a_clue_s_sky_only_at_its_date() {
        let cases = go_cases();
        for flags in 0..FLAGS.pow(6) {
            let holding: Vec<&Case> = cases
                .iter()
                .filter(|c| {
                    c.when
                        .iter()
                        .all(|(n, set)| *n == AT_CLUES && set.contains(&flags))
                })
                .collect();
            let [case] = holding.as_slice() else {
                panic!("{flags}")
            };
            let digits: Vec<u16> = (0..6).map(|i| flags / FLAGS.pow(i) % FLAGS).collect();
            let view = (1..4)
                .find(|&k| digits.iter().all(|&d| d == k))
                .unwrap_or(0);
            assert_eq!(case.writes, [Write::Set(VIEW, view)], "{flags}");
        }
        // A part is at most one clue's date.
        for i in 0..6 {
            let at: BTreeSet<u16> = CLUES.iter().map(|d| d.parts()[i]).collect();
            assert_eq!(at.len(), 3);
        }
        for (a, b) in [(0, 1), (0, 2), (1, 2)] {
            assert_ne!(CLUES[a].parts(), CLUES[b].parts());
        }
    }

    #[test]
    fn the_digits_are_those_the_engine_shows() {
        // The engine shows the day's tens and the year's leading zeros blank, and the
        // time on a twelve-hour clock.
        assert_eq!((day_tens(&[9]), day_units(&[9])), (10, 9));
        assert_eq!((day_tens(&[31]), day_units(&[31])), (3, 1));
        let year = |y: u16| {
            let (c, n) = (y / 100, y % 100);
            [
                year_thousands(&[c]),
                year_hundreds(&[c]),
                year_tens(&[u16::from(c == 0), n]),
                year_units(&[n]),
            ]
        };
        assert_eq!(year(0), [10, 10, 10, 0]);
        assert_eq!(year(50), [10, 10, 5, 0]);
        assert_eq!(year(305), [10, 3, 0, 5]);
        assert_eq!(year(1207), [1, 2, 0, 7]);
        let clock = |h: u16| (hour_tens(&[h]), hour_units(&[h]), afternoon(&[h]));
        assert_eq!(clock(0), (1, 2, 0));
        assert_eq!(clock(5), (10, 5, 0));
        assert_eq!(clock(10), (1, 0, 0));
        assert_eq!(clock(12), (1, 2, 1));
        assert_eq!(clock(18), (10, 6, 1));
        assert_eq!(clock(23), (1, 1, 1));
        assert_eq!((minute_tens(&[57]), minute_units(&[57])), (5, 7));
    }

    #[test]
    fn the_viewer_shows_the_engine_s_window_of_the_sky() {
        // The start date, and a date at the end of every range.
        assert_eq!(START.window(), (0, 85));
        assert_eq!(date(11, 31, 9999, 23, 59).window(), (402, 135));
        let rest = [71, 2, 4503, 0, 0, 105, 106, 4504, 0, 0, 105, 106];
        let words = viewer_words(&rest).unwrap();
        assert_eq!(&words[..2], &[VIEWER, 8]);
        // The start date's window in the dark image, its rows counted from the bottom.
        assert_eq!(&words[2..7], &[4503, 0, 512 - 85 - 106, 105, 512 - 85]);
        assert_eq!(words[2 + 5 * 4], 4504);
        assert_eq!(viewer(&[1, 2]), 6);
    }

    #[test]
    fn the_controls_step_on_their_close_ups_and_show_them_elsewhere() {
        // The year's buttons step the years within the century on its close-up, and
        // the slider's halves by ten.
        let [back] = control_buttons(CLOSE_UPS[3], BACK[2])
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(back.cases[0].writes[0], Write::Subtract(YEARS, 1));
        let [up, down] = control_buttons(CLOSE_UPS[3], SLIDERS[2])
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(
            (up.band, down.band),
            (Band { index: 0, of: 2 }, Band { index: 1, of: 2 })
        );
        assert_eq!(up.cases[0].writes[0], Write::Subtract(YEARS, 10));
        assert_eq!(down.cases[0].writes[0], Write::Add(YEARS, 10));
        // On the panel's card the controls show the centuries' close-up; on the other
        // close-ups they do nothing.
        for handlers in [BACK[2], ON[2], SLIDERS[2]] {
            let [shows] = control_buttons(PANEL, handlers)
                .unwrap()
                .try_into()
                .unwrap();
            assert_eq!(shows.cases[0].to, Some(CLOSE_UPS[2]));
            for card in [CLOSE_UPS[0], CLOSE_UPS[5]] {
                assert_eq!(control_buttons(card, handlers), Some(Vec::new()));
            }
        }
        assert!(control_buttons(PANEL, [158, 159, 160]).is_none());
    }

    #[test]
    fn each_card_of_the_panel_draws_only_its_own_digits() {
        assert_eq!(at_rest(PANEL).unwrap().len(), 12);
        assert_eq!(at_rest(CLOSE_UPS[4]).unwrap().len(), 9);
        assert!(!at_rest(CLOSE_UPS[1]).unwrap().contains(&74));
        assert_eq!(at_rest(4497), None);
    }

    #[test]
    fn the_parts_are_the_catalogue_s() {
        let start = START.parts();
        for (part, &initial) in PARTS.iter().zip(&start) {
            let entry = lookup("myst", part.number).unwrap();
            assert_eq!((entry.values, entry.initial), (part.last + 1, initial));
            assert_eq!(entry.life(), Some(crate::Life::Card));
        }
        // The flags start at the start date's.
        let entry = lookup("myst", AT_CLUES).unwrap();
        assert_eq!(
            (entry.values, entry.initial),
            (FLAGS.pow(6), flags_at(start))
        );
        assert_eq!(entry.life(), Some(crate::Life::Card));
        let view = lookup("myst", VIEW).unwrap();
        assert_eq!((view.values, view.initial), (VIEWS, 0));
        let viewer = lookup("myst", VIEWER).unwrap();
        assert_eq!((viewer.values, viewer.initial), (2 * VIEWS, VIEWS));
    }
}
