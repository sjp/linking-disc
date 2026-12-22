//! Myst Island's rocket as the disc carries it. In the game the rocket's panel (card
//! 4530) has five sliders, each dragged up or down a scale of 36 notes, which it plays
//! while the generator gives the rocket the right power, and a lever which, pulled with
//! that power, plays the five notes and, if they are those the engine holds, shows the
//! linking book to Selenitic; a click on the book plays its fly-by and a second links.
//! The piano (card 4532) plays each key's note with that power and changes nothing.
//!
//! On the disc each slider has a close-up, a copy of the panel's card that draws only
//! that slider, at its note: there the upper half of the slider's track steps it a note
//! up and the lower half a note down, stopping at the ends; on the panel and the other
//! close-ups the slider's hotspot shows its close-up, and the ways out of a close-up
//! lead back to the panel. The lever is a button that shows the book at the engine's
//! notes with the rocket powered, as save codes keep the power, and otherwise goes back
//! to its card, as the lever springs back. The piano's keys are buttons that show the
//! piano again and change nothing (their notes are not played): its 36 keys and the card's
//! two ways out are more than a menu holds, so the keyboard is split into two halves,
//! each a close-up of the piano with its keys, which the piano's card shows. The notes
//! are here as plain facts. `docs/puzzles.md` (Myst Island: the rocket) describes the
//! design.

use ld_mohawk::{Action, Rect};

use crate::actions::{Band, Case, ControlButton, When, Write};
use crate::clock::{not_all, one};
use crate::generator::POWERED;
use crate::handlers::{control_handlers, control_words};
use crate::safe::controls_at_rest;
use crate::variants::SCRATCH;
use crate::{Card, Hotspot, Stack};

/// The rocket's panel, with the sliders, the lever and the book.
pub(crate) const PANEL: u16 = 4530;
/// The piano.
pub(crate) const PIANO: u16 = 4532;
/// The sliders, left to right, catalogue numbers 1121 to 1125: each a note from 0, the
/// top of its scale, to 35, the bottom. The engine keeps a slider's height and works
/// out its note; the disc keeps the note, which is all the lever compares.
pub(crate) const SLIDERS: [u16; 5] = [1121, 1122, 1123, 1124, 1125];
/// The notes of a slider's scale.
const NOTES: u16 = 36;
/// The sliders at the engine's notes, catalogue number 1133: a bit for each, in the
/// order of [`SLIDERS`]. Not the engine's: the sliders keep it as they step, so that
/// the lever reads one number rather than the five notes together, more combinations
/// than a card is tried in.
pub(crate) const MATCHED: u16 = 1133;
const ALL_MATCHED: u16 = (1 << SLIDERS.len()) - 1;
/// The notes the engine compares the sliders with when the lever is pulled, left to
/// right.
const ANSWER: [u16; 5] = [28, 16, 13, 23, 30];
/// The close-ups of the sliders, left to right: copies of the panel's card, numbered as
/// the card followed by the slider's place from 0.
pub(crate) const CLOSE_UPS: [u16; 5] = [45300, 45301, 45302, 45303, 45304];
/// The two halves of the piano's keyboard, the lower notes (left) first: copies of the
/// piano's card, numbered as the card followed by 20 and 21.
pub(crate) const HALVES: [u16; 2] = [45320, 45321];

/// A slider, by its mouse-down, drag and mouse-up handlers.
pub(crate) const SLIDER: [u16; 3] = [158, 159, 160];
/// The lever, by its mouse-down, drag and mouse-up handlers.
pub(crate) const LEVER: [u16; 3] = [163, 165, 166];
/// A piano key, by its mouse-down, drag and mouse-up handlers.
pub(crate) const KEY: [u16; 3] = [161, 157, 162];
/// The click on the book once it is shown: its fly-by, after which a click links.
pub(crate) const OPEN_BOOK: u16 = 164;
/// The panel's `INIT` handler, which puts the sliders where the engine keeps them, and
/// its `EXIT` handler, which forgets them and the book; and the piano's `INIT`.
pub(crate) const PANEL_INIT: u16 = 219;
pub(crate) const PANEL_EXIT: u16 = 308;
pub(crate) const PIANO_INIT: u16 = 205;

/// The book on the panel, by the card's scratch value: put away, shown, open.
const BOOK_SHOWN: u16 = 1;
const BOOK_OPEN: u16 = 2;

/// Enabled, in a hotspot's flags.
const ENABLED: u16 = 2;

/// A panel of sliders, each stepped a note at a time on a close-up of its own, a copy
/// of the panel's card that draws only that slider, where the upper half of the
/// slider's track steps it a note up and the lower half a note down, stopping at the
/// ends; on the panel and the other close-ups the slider's hotspot shows its close-up,
/// and the ways out of a close-up lead back to the panel. Beside the sliders the panel
/// keeps which of them are at the engine's notes, a bit for each, so that its check
/// reads one number rather than every slider's note together, more combinations than a
/// card is tried in.
pub(crate) struct SliderPanel {
    /// The panel's card.
    pub(crate) panel: u16,
    /// A slider, by its mouse-down, drag and mouse-up handlers.
    pub(crate) handlers: [u16; 3],
    /// The sliders, left to right, each a note from 0, the top of its scale.
    pub(crate) sliders: &'static [u16],
    /// The notes of a slider's scale.
    pub(crate) notes: u16,
    /// The notes the engine compares the sliders with, left to right.
    pub(crate) answer: &'static [u16],
    /// The sliders at the engine's notes: a bit for each, in the order of `sliders`.
    pub(crate) matched: u16,
    /// The close-ups of the sliders, left to right.
    pub(crate) close_ups: &'static [u16],
    /// The height at which the disc draws each note of a slider whose scale runs from
    /// one height to another.
    pub(crate) heights: fn(u16, u16) -> Vec<u16>,
}

/// The rocket's sliders.
pub(crate) const SLIDER_PANEL: SliderPanel = SliderPanel {
    panel: PANEL,
    handlers: SLIDER,
    sliders: &SLIDERS,
    notes: NOTES,
    answer: &ANSWER,
    matched: MATCHED,
    close_ups: &CLOSE_UPS,
    heights: note_heights,
};

impl SliderPanel {
    /// [`SliderPanel::matched`] with every slider at its note.
    pub(crate) fn all_matched(&self) -> u16 {
        (1 << self.sliders.len()) - 1
    }

    /// Whether a catalogue number is one of the sliders, drawn at its note.
    pub(crate) fn is_slider(&self, number: u16) -> bool {
        self.sliders.contains(&number)
    }

    /// A slider's buttons on `card`, by the slider's number: on its own close-up a
    /// note up (the upper half of its track) and a note down (the lower half),
    /// stopping at the ends, each keeping whether the slider is at the engine's note;
    /// elsewhere a button that shows its close-up. `None` for any other number.
    pub(crate) fn buttons(&self, card: u16, slider: u16) -> Option<Vec<ControlButton>> {
        let place = self.sliders.iter().position(|&s| s == slider)?;
        let bit = 1 << place;
        let answer = self.answer[place];
        let last = self.notes - 1;
        let step = |index: u16, write: Write, to: &dyn Fn(u16) -> u16| {
            let cases = (0..self.notes)
                .map(|note| {
                    let after = to(note);
                    let mut writes = vec![write];
                    if after == answer && note != answer {
                        writes.push(Write::AddBit(self.matched, bit));
                    } else if note == answer && after != answer {
                        writes.push(Write::Subtract(self.matched, bit));
                    }
                    Case::new(vec![(slider, one(note))], writes)
                })
                .collect();
            ControlButton {
                band: Band { index, of: 2 },
                cases,
            }
        };
        Some(if card == self.close_ups[place] {
            vec![
                step(0, Write::Subtract(slider, 1), &|n| n.saturating_sub(1)),
                step(1, Write::Add(slider, 1), &|n| (n + 1).min(last)),
            ]
        } else {
            vec![ControlButton {
                band: Band::WHOLE,
                cases: vec![Case {
                    when: Vec::new(),
                    writes: Vec::new(),
                    to: Some(self.close_ups[place]),
                }],
            }]
        })
    }

    /// The sliders a card of the panel draws at rest: the panel's card all of them, a
    /// close-up the others; `None` for any other card.
    pub(crate) fn at_rest(&self, card: u16) -> Option<Vec<u16>> {
        controls_at_rest(card, self.panel, self.sliders, self.close_ups)
    }

    /// `out` with the panel's card of `stack` and the close-ups of its sliders, if the
    /// card has the sliders: on every card each slider's hotspot names its slider in
    /// its image switch's variable and covers the slider's whole track. Whether it
    /// had them.
    pub(crate) fn add_close_ups(&self, stack: &Stack, out: &mut Stack) -> bool {
        let Some(panel) = stack.cards.get(&self.panel) else {
            return false;
        };
        if !panel
            .hotspots
            .iter()
            .any(|h| handlers_of(h) == Some(self.handlers))
        {
            return false;
        }
        out.cards.insert(self.panel, self.copy(panel, None));
        for (place, &id) in self.close_ups.iter().enumerate() {
            let mut card = self.copy(panel, Some(place));
            card.id = id;
            out.cards.insert(id, card);
        }
        true
    }

    /// The panel's card, or the close-up of the slider at `place`.
    fn copy(&self, panel: &Card, place: Option<usize>) -> Card {
        let mut card = panel.clone();
        let mut sliders = self.sliders.iter();
        for hotspot in &mut card.hotspots {
            if handlers_of(hotspot) != Some(self.handlers) {
                continue;
            }
            let Some(&slider) = sliders.next() else {
                break;
            };
            let Some((top, bottom)) = scale(hotspot) else {
                continue;
            };
            let rect = &mut hotspot.record.rect;
            let half = (rect.bottom - rect.top) / 2;
            let (top, bottom) = (
                i16::try_from(top).unwrap_or(i16::MAX),
                i16::try_from(bottom).unwrap_or(i16::MAX),
            );
            *rect = Rect {
                top: top - half,
                bottom: bottom + half,
                ..*rect
            };
            if let Ok(Action::Switch { rest, .. }) = &mut hotspot.action
                && let Some(variable) = rest.first_mut()
            {
                *variable = slider;
            }
        }
        if place.is_some() {
            lead_back(&mut card, self.panel);
        }
        card
    }
}

/// A rocket slider's buttons on `card`, by the slider's number.
pub(crate) fn slider_buttons(card: u16, slider: u16) -> Option<Vec<ControlButton>> {
    SLIDER_PANEL.buttons(card, slider)
}

/// The lever on `card`, while the book is put away: with the rocket powered and every
/// slider at the engine's note, as [`MATCHED`] keeps it, it shows the book; otherwise it goes back to the card,
/// as the lever springs back.
pub(crate) fn lever_buttons(card: u16) -> Vec<ControlButton> {
    let parts = [(POWERED, 1, 2), (MATCHED, ALL_MATCHED, ALL_MATCHED + 1)];
    let put_away = (SCRATCH, one(0));
    let mut right: When = parts.iter().map(|&(n, v, _)| (n, one(v))).collect();
    right.push(put_away.clone());
    let mut cases = vec![Case::new(right, vec![Write::Set(SCRATCH, BOOK_SHOWN)])];
    cases.extend(not_all(&parts).into_iter().map(|mut when| {
        when.push(put_away.clone());
        Case {
            when,
            writes: Vec::new(),
            to: Some(card),
        }
    }));
    vec![ControlButton {
        band: Band::WHOLE,
        cases,
    }]
}

/// The book clicked once shown: it opens, and a second click links.
pub(crate) fn open_book_cases() -> Vec<Case> {
    vec![Case::new(Vec::new(), vec![Write::Set(SCRATCH, BOOK_OPEN)])]
}

/// A piano key on `card`: the card is shown again. Its note is not played.
pub(crate) fn key_buttons(card: u16) -> Vec<ControlButton> {
    vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![Case {
            when: Vec::new(),
            writes: Vec::new(),
            to: Some(card),
        }],
    }]
}

/// The sliders a card of the panel draws at rest: the panel's card all five, a close-up
/// the other four; `None` for any other card.
pub(crate) fn at_rest(card: u16) -> Option<Vec<u16>> {
    SLIDER_PANEL.at_rest(card)
}

/// The height, as the engine keeps it, at which the disc draws each note of a slider
/// whose scale runs from height `top` to `bottom`: the highest that plays the note.
pub(crate) fn note_heights(top: u16, bottom: u16) -> Vec<u16> {
    let span = u32::from(bottom.saturating_sub(top));
    let steps = u32::from(NOTES - 1);
    (0..NOTES)
        .map(|n| top + u16::try_from((u32::from(n) * span).div_ceil(steps)).unwrap_or(0))
        .collect()
}

/// The control handlers of a hotspot, if it is a control.
fn handlers_of(hotspot: &Hotspot) -> Option<[u16; 3]> {
    match &hotspot.action {
        Ok(Action::Switch { rest, .. }) => control_handlers(rest),
        _ => None,
    }
}

/// The top and bottom of a slider's scale, from its control words.
fn scale(hotspot: &Hotspot) -> Option<(u16, u16)> {
    let Ok(Action::Switch { rest, .. }) = &hotspot.action else {
        return None;
    };
    let words = control_words(rest)?;
    Some((*words.get(3)?, *words.get(4)?))
}

/// `stack` with the close-ups of the rocket's sliders and the halves of its piano, if
/// it has them. On every card of the panel each slider's hotspot names its slider in
/// its image switch's variable and covers the slider's whole track; the ways out of a
/// close-up lead back to the panel. The piano's card shows its two halves instead of
/// its keys, and each half has its own keys, its ways out leading back to the piano.
/// `None` if the stack has neither.
pub(crate) fn with_close_ups(stack: &Stack) -> Option<Stack> {
    if stack.name != "myst" {
        return None;
    }
    let mut out = stack.clone();
    let mut changed = SLIDER_PANEL.add_close_ups(stack, &mut out);
    if let Some(piano) = stack.cards.get(&PIANO)
        && let Some(halves) = keyboard_halves(piano)
    {
        out.cards.insert(PIANO, piano_card(piano, &halves));
        for (half, &id) in HALVES.iter().enumerate() {
            let mut card = piano.clone();
            card.id = id;
            card.hotspots
                .retain(|h| handlers_of(h) != Some(KEY) || halves[half].contains(&h.index()));
            lead_back(&mut card, PIANO);
            out.cards.insert(id, card);
        }
        changed = true;
    }
    changed.then_some(out)
}

/// The ways out of `card` lead to `to`.
fn lead_back(card: &mut Card, to: u16) {
    for hotspot in &mut card.hotspots {
        if hotspot.record.go_to_card().is_some() {
            hotspot.record.destination = to;
        }
    }
}

/// The keys of each half of the piano's keyboard, by hotspot index: those left of its
/// middle, then the others. `None` if the card has no keys.
fn keyboard_halves(piano: &Card) -> Option<[Vec<u16>; 2]> {
    let keys: Vec<&Hotspot> = piano
        .hotspots
        .iter()
        .filter(|h| handlers_of(h) == Some(KEY))
        .collect();
    let left = keys.iter().map(|h| h.record.rect.left).min()?;
    let right = keys.iter().map(|h| h.record.rect.right).max()?;
    let middle = i32::from(left) + i32::from(right);
    let mut halves = [Vec::new(), Vec::new()];
    for key in keys {
        let centre = i32::from(key.record.rect.left) + i32::from(key.record.rect.right);
        halves[usize::from(centre >= middle)].push(key.index());
    }
    Some(halves)
}

/// The piano's card with a hotspot for each half of the keyboard, showing its close-up,
/// in place of the keys: the first key of the half, made a plain way to the close-up
/// over the half's keys.
fn piano_card(piano: &Card, halves: &[Vec<u16>; 2]) -> Card {
    let mut card = piano.clone();
    let mut shown = Vec::new();
    for (half, keys) in halves.iter().enumerate() {
        let in_half: Vec<&Hotspot> = piano
            .hotspots
            .iter()
            .filter(|h| keys.contains(&h.index()))
            .collect();
        let Some(first) = in_half.first() else {
            continue;
        };
        let rect = Rect {
            left: in_half
                .iter()
                .map(|h| h.record.rect.left)
                .min()
                .unwrap_or(0),
            top: in_half.iter().map(|h| h.record.rect.top).min().unwrap_or(0),
            right: in_half
                .iter()
                .map(|h| h.record.rect.right)
                .max()
                .unwrap_or(0),
            bottom: in_half
                .iter()
                .map(|h| h.record.rect.bottom)
                .max()
                .unwrap_or(0),
        };
        shown.push(Hotspot {
            record: ld_mohawk::Hotspot {
                index: first.index(),
                kind: 0,
                flags: ENABLED,
                rect,
                destination: HALVES[half],
                payload: Vec::new(),
            },
            cursor: first.cursor.clone(),
            action: Ok(Action::None),
        });
    }
    card.hotspots.retain(|h| handlers_of(h) != Some(KEY));
    card.hotspots.extend(shown);
    card.hotspots.sort_by_key(Hotspot::index);
    card
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    /// Whether `when` holds with the power, the sliders at the engine's notes and the
    /// card's scratch value.
    fn holds(when: &When, (powered, matched, book): (u16, u16, u16)) -> bool {
        when.iter().all(|(n, set)| {
            set.contains(&match *n {
                POWERED => powered,
                MATCHED => matched,
                SCRATCH => book,
                n => panic!("{n}"),
            })
        })
    }

    #[test]
    fn the_lever_shows_the_book_only_at_the_engine_s_notes_with_power() {
        let [lever] = lever_buttons(PANEL).try_into().unwrap();
        let mut shown = 0;
        for powered in 0..2 {
            for matched in 0..=ALL_MATCHED {
                for book in 0..3 {
                    let state = (powered, matched, book);
                    let holding: Vec<&Case> = lever
                        .cases
                        .iter()
                        .filter(|c| holds(&c.when, state))
                        .collect();
                    if book != 0 {
                        assert!(holding.is_empty(), "{state:?}");
                        continue;
                    }
                    let [case] = holding.as_slice() else {
                        panic!("{state:?}: {} cases", holding.len())
                    };
                    if powered == 1 && matched == ALL_MATCHED {
                        assert_eq!(case.writes, [Write::Set(SCRATCH, BOOK_SHOWN)]);
                        assert_eq!(case.to, None);
                        shown += 1;
                    } else {
                        assert!(case.writes.is_empty(), "{state:?}");
                        assert_eq!(case.to, Some(PANEL));
                    }
                }
            }
        }
        assert_eq!(shown, 1);
    }

    #[test]
    fn the_sliders_keep_which_are_at_the_engine_s_notes() {
        // Every walk of a slider up and down its scale keeps its bit set exactly at
        // its note.
        for (place, &slider) in SLIDERS.iter().enumerate() {
            let buttons = slider_buttons(CLOSE_UPS[place], slider).unwrap();
            let bit = 1 << place;
            let (mut note, mut matched) = (NOTES - 1, 0u16);
            let walk = (0..40)
                .map(|_| 0)
                .chain((0..40).map(|_| 1))
                .chain((0..20).map(|_| 0));
            for button in walk {
                let holding: Vec<&Case> = buttons[button]
                    .cases
                    .iter()
                    .filter(|c| c.when == [(slider, one(note))])
                    .collect();
                let [case] = holding.as_slice() else {
                    panic!("{place} {note}")
                };
                for write in &case.writes {
                    match *write {
                        Write::Subtract(n, 1) if n == slider => note = note.saturating_sub(1),
                        Write::Add(n, 1) if n == slider => note = (note + 1).min(NOTES - 1),
                        Write::AddBit(MATCHED, b) => {
                            assert_eq!(matched & b, 0);
                            matched += b;
                        }
                        Write::Subtract(MATCHED, b) => {
                            assert_eq!(matched & b, b);
                            matched -= b;
                        }
                        other => panic!("{other:?}"),
                    }
                }
                assert_eq!(matched == bit, note == ANSWER[place], "{place} {note}");
            }
        }
    }

    #[test]
    fn a_slider_steps_on_its_close_up_and_is_shown_elsewhere() {
        for (place, &slider) in SLIDERS.iter().enumerate() {
            let own = slider_buttons(CLOSE_UPS[place], slider).unwrap();
            assert_eq!(own.len(), 2);
            assert_eq!(own[0].cases[0].writes[0], Write::Subtract(slider, 1));
            assert_eq!(own[1].cases[0].writes[0], Write::Add(slider, 1));
            assert_eq!((own[0].band.index, own[1].band.index), (0, 1));
            for card in [PANEL, CLOSE_UPS[(place + 1) % 5]] {
                let [shows] = slider_buttons(card, slider).unwrap().try_into().unwrap();
                assert_eq!(shows.cases[0].to, Some(CLOSE_UPS[place]));
            }
        }
        assert!(slider_buttons(PANEL, 300).is_none());
    }

    #[test]
    fn notes_are_drawn_at_the_highest_height_that_plays_them() {
        let heights = note_heights(216, 277);
        assert_eq!(heights.len(), 36);
        assert_eq!((heights[0], heights[35]), (216, 277));
        // The engine's note for a height: its place on the scale, in 35 steps.
        let note = |h: u16| (h - 216) * 35 / 61;
        for (n, &h) in heights.iter().enumerate() {
            assert_eq!(usize::from(note(h)), n);
            if h > 216 {
                assert_eq!(usize::from(note(h - 1)), n - 1);
            }
        }
    }

    #[test]
    fn each_card_of_the_panel_draws_only_its_own_slider() {
        assert_eq!(at_rest(PANEL).unwrap().len(), 5);
        assert_eq!(at_rest(45302), Some(vec![1121, 1122, 1124, 1125]));
        assert_eq!(at_rest(4529), None);
    }

    #[test]
    fn the_sliders_are_the_catalogue_s() {
        for slider in SLIDERS {
            let entry = lookup("myst", slider).unwrap();
            assert_eq!((entry.values, entry.initial), (NOTES, NOTES - 1));
            assert_eq!(entry.life(), Some(crate::Life::Card));
        }
        // None starts at its note.
        assert!(ANSWER.iter().all(|&n| n != NOTES - 1));
        let matched = lookup("myst", MATCHED).unwrap();
        assert_eq!((matched.values, matched.initial), (ALL_MATCHED + 1, 0));
        assert_eq!(matched.life(), Some(crate::Life::Card));
    }
}
