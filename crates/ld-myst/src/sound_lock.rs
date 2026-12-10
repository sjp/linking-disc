//! Selenitic's sound lock as the disc carries it. In the game the lock's card (1147)
//! has five sliders, each dragged up or down a scale of ten notes, playing them as it
//! goes, and a button that plays the five notes in turn and, if they are those the
//! engine holds, opens the door to the age's linking book; nothing records that the
//! door opened.
//!
//! On the disc the sliders are a panel of sliders as the rocket's are (`rocket.rs`):
//! each slider has a close-up, a copy of the lock's card that draws only that slider,
//! at its note, where the upper half of its track steps it a note up and the lower half
//! a note down, stopping at the ends; on the lock's card and the other close-ups the
//! slider's hotspot shows its close-up, and the ways out of a close-up lead back to the
//! lock's card. Beside the sliders the lock keeps which of them are at the engine's
//! notes, so that the button reads one number. The button, at the engine's notes,
//! shows the door open; otherwise it goes back to the card it is on, as its light goes
//! out. The notes are here as plain facts; until sound comes, a slider's step and the
//! button play nothing. `docs/puzzles.md` (Selenitic: the sound lock) describes the
//! design.

use crate::Stack;
use crate::actions::{Band, Case, ControlButton};
use crate::clock::{not_all, one};
use crate::rocket::SliderPanel;

/// The lock's card, and the door open, which the lock's button shows at the answer.
pub(crate) const LOCK: u16 = 1147;
const DOOR_OPEN: u16 = 1140;
/// The lock's button, by its place in the card's hotspots.
const BUTTON: u16 = 5;
/// The sliders, left to right, catalogue numbers 20 to 24: each a note from 0, the top
/// of its scale, to 9, the bottom. The engine keeps a slider's height on its track and
/// works out its note; the disc keeps the note, which is all the button compares.
const SLIDERS: [u16; 5] = [20, 21, 22, 23, 24];
const NOTES: u16 = 10;
/// The sliders at the engine's notes, catalogue number 1137: a bit for each, in the
/// order of [`SLIDERS`]. Not the engine's.
pub(crate) const MATCHED: u16 = 1137;
/// The notes the engine compares the sliders with when the button is pressed, left to
/// right.
const ANSWER: [u16; 5] = [5, 9, 0, 6, 7];
/// The close-ups of the sliders, left to right: copies of the lock's card, numbered as
/// the card followed by the slider's place from 1.
const CLOSE_UPS: [u16; 5] = [11471, 11472, 11473, 11474, 11475];

/// A slider, by its mouse-down, drag and mouse-up handlers; the button's handler; and
/// the card's `INIT` handler, which puts the sliders where the engine keeps them.
pub(crate) const SLIDER: [u16; 3] = [113, 112, 114];
const BUTTON_HANDLER: u16 = 115;
const LOCK_INIT: u16 = 204;

/// The lock's sliders.
pub(crate) const SLIDER_PANEL: SliderPanel = SliderPanel {
    panel: LOCK,
    handlers: SLIDER,
    sliders: &SLIDERS,
    notes: NOTES,
    answer: &ANSWER,
    matched: MATCHED,
    close_ups: &CLOSE_UPS,
    heights: note_heights,
};

/// The height at which the engine draws each note of a slider whose track runs from
/// height `top` to `bottom`: the track cut into ten equal steps, each note in the
/// middle of its step, except the first and the last, at the track's ends.
pub(crate) fn note_heights(top: u16, bottom: u16) -> Vec<u16> {
    let step = (bottom.saturating_sub(top) + 1) / NOTES;
    (0..NOTES)
        .map(|n| match n {
            0 => top,
            n if n == NOTES - 1 => bottom,
            n => top + step * n + step / 2,
        })
        .collect()
}

/// The sliders a card of the lock draws at rest: the lock's card all five, a close-up
/// the other four; `None` for any other card.
pub(crate) fn at_rest(card: u16) -> Option<Vec<u16>> {
    SLIDER_PANEL.at_rest(card)
}

/// The buttons that the lock gives a hotspot in place of its script, by card and
/// hotspot: the lock's button, on the lock's card and its close-ups; `None` for any
/// other.
pub(crate) fn buttons(card: u16, index: u16) -> Option<Vec<ControlButton>> {
    (index == BUTTON && (card == LOCK || CLOSE_UPS.contains(&card))).then(|| lock_button(card))
}

/// The lock's button on `card`: with every slider at the engine's note, as [`MATCHED`]
/// keeps it, it shows the door open; otherwise it goes back to the card, as its light
/// goes out.
fn lock_button(card: u16) -> Vec<ControlButton> {
    let all = SLIDER_PANEL.all_matched();
    let parts = [(MATCHED, all, all + 1)];
    let mut cases = vec![Case {
        when: vec![(MATCHED, one(all))],
        writes: Vec::new(),
        to: Some(DOOR_OPEN),
    }];
    cases.extend(not_all(&parts).into_iter().map(|when| Case {
        when,
        writes: Vec::new(),
        to: Some(card),
    }));
    vec![ControlButton {
        band: Band::WHOLE,
        cases,
    }]
}

/// The cases of the lock's handlers: the card's entry, which puts the sliders where
/// they are kept, and the button's, which the disc gives the button in its place,
/// change nothing. `None` for any other handler.
pub(crate) fn handler_cases(number: u16) -> Option<Vec<Case>> {
    [LOCK_INIT, BUTTON_HANDLER].contains(&number).then(Vec::new)
}

/// `stack` with the close-ups of the lock's sliders, if it is Selenitic with the lock.
/// `None` if the lock's card has no slider.
pub(crate) fn with_close_ups(stack: &Stack) -> Option<Stack> {
    if stack.name != "selen" {
        return None;
    }
    let mut out = stack.clone();
    SLIDER_PANEL.add_close_ups(stack, &mut out).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::Write;
    use crate::lookup;

    #[test]
    fn the_button_shows_the_door_only_with_every_slider_at_its_note() {
        let [button] = buttons(LOCK, BUTTON).unwrap().try_into().unwrap();
        for matched in 0..32 {
            let holding: Vec<&Case> = button
                .cases
                .iter()
                .filter(|c| {
                    c.when
                        .iter()
                        .all(|(n, set)| *n == MATCHED && set.contains(&matched))
                })
                .collect();
            let [case] = holding.as_slice() else {
                panic!("{matched}: {} cases", holding.len())
            };
            assert!(case.writes.is_empty());
            let to = if matched == 31 { DOOR_OPEN } else { LOCK };
            assert_eq!(case.to, Some(to), "{matched}");
        }
        let [on_close_up] = buttons(CLOSE_UPS[3], BUTTON).unwrap().try_into().unwrap();
        assert!(on_close_up.cases.iter().any(|c| c.to == Some(CLOSE_UPS[3])));
        assert!(buttons(LOCK, 4).is_none());
        assert!(buttons(1139, BUTTON).is_none());
    }

    #[test]
    fn the_sliders_keep_which_are_at_the_engine_s_notes() {
        // Every walk of a slider up and down its scale keeps its bit set exactly at
        // its note, from the note it starts at.
        for (place, &slider) in SLIDERS.iter().enumerate() {
            let buttons = SLIDER_PANEL.buttons(CLOSE_UPS[place], slider).unwrap();
            assert_eq!(buttons.len(), 2);
            let bit = 1 << place;
            let mut note = lookup("selen", slider).unwrap().initial;
            let mut matched = lookup("selen", MATCHED).unwrap().initial & bit;
            let walk = (0..12)
                .map(|_| 1)
                .chain((0..12).map(|_| 0))
                .chain((0..6).map(|_| 1));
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
            for card in [LOCK, CLOSE_UPS[(place + 1) % 5]] {
                let [shows] = SLIDER_PANEL
                    .buttons(card, slider)
                    .unwrap()
                    .try_into()
                    .unwrap();
                assert_eq!(shows.cases[0].to, Some(CLOSE_UPS[place]));
            }
        }
        assert!(SLIDER_PANEL.buttons(LOCK, 25).is_none());
    }

    #[test]
    fn notes_are_drawn_where_the_engine_leaves_them() {
        // The engine's track runs 119 pixels; a slider let go is put in the middle of
        // the twelfth of the track it is in, the first and last at the ends.
        let heights = note_heights(84, 203);
        assert_eq!(heights, [84, 102, 114, 126, 138, 150, 162, 174, 186, 203]);
        // The engine's note for a height: its twelfth of the track.
        for (n, &h) in heights.iter().enumerate() {
            assert_eq!(usize::from(((h - 84) / 12).min(9)), n);
        }
    }

    #[test]
    fn each_card_of_the_lock_draws_only_its_own_slider() {
        assert_eq!(at_rest(LOCK), Some(SLIDERS.to_vec()));
        assert_eq!(at_rest(11473), Some(vec![20, 21, 23, 24]));
        assert_eq!(at_rest(1139), None);
    }

    #[test]
    fn the_sliders_are_the_catalogue_s() {
        let mut at = 0;
        for (place, slider) in SLIDERS.into_iter().enumerate() {
            let entry = lookup("selen", slider).unwrap();
            assert_eq!(
                (entry.values, entry.life()),
                (NOTES, Some(crate::Life::Card))
            );
            if entry.initial == ANSWER[place] {
                at |= 1 << place;
            }
        }
        let matched = lookup("selen", MATCHED).unwrap();
        assert_eq!((matched.values, matched.initial), (32, at));
        assert_eq!(matched.life(), Some(crate::Life::Card));
    }
}
