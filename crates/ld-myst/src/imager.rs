//! Myst Island's dock imager as the disc carries it. In the game a panel by the
//! forechamber's door picks a recording with two digits, each stepped up or down by a
//! button, and the imager's play button shows it: the mountain and the water turn on
//! and off, the others play. The panel's erase button erases the selected recording
//! only if it is pressed a second time late in a ticking sequence that a first press
//! starts. On the disc the digit and play buttons are as in the game, and erasing is a
//! fixed confirmation: a first press lights the erase button, a second press erases,
//! and any other button of the panel, or leaving it, puts the light out. The
//! selections of the recordings are here as plain facts. `docs/puzzles.md` (Myst
//! Island: the dock imager) describes the design.

use std::collections::BTreeSet;

use ld_mohawk::{Action, Opcode};

use crate::actions::{Case, When, Write};
use crate::clock::one;
use crate::nav::entries;
use crate::{Card, Stack};

/// The imager's card, with its play button.
const IMAGER: u16 = 4698;
/// The panel by the door, with the digits and the erase button.
const PANEL: u16 = 4709;
/// The erase button, the panel's hotspot that calls [`ERASE`].
const ERASE_HOTSPOT: usize = 0;

/// The selection, catalogue number 1108: the two digits as one number, 0 to 99.
pub(crate) const SELECTION: u16 = 1108;
const SELECTIONS: u16 = 100;
/// The imager on, 1109: whether the mountain or the water is shown.
pub(crate) const ON: u16 = 1109;
/// The recordings erased, 1110: a bit per recording, in the order of [`RECORDINGS`].
pub(crate) const ERASED: u16 = 1110;
const ERASED_VALUES: u16 = 16;
/// The erase button lit, 310: the game's ticking sequence, kept by the disc as whether
/// the first press has been made. The panel's `INIT` sets it to 0.
pub(crate) const ARMED: u16 = 310;
pub(crate) const ARMED_VALUES: u16 = 2;

/// The selection of each recording the imager holds, by its picture (var 51) from 1:
/// the mountain, the water, Atrus and the marker switches. Any other selection shows
/// nothing.
const RECORDINGS: [u16; 4] = [40, 67, 8, 47];
/// The pictures of the mountain and the water, which the imager turns on and off; the
/// others play.
const MOUNTAIN: u16 = 1;
const WATER: u16 = 2;
/// The imager's picture, var 51: 0 none, or the recording's place in [`RECORDINGS`]
/// from 1.
const PICTURE: u16 = 51;

/// The handler of the digit buttons: the variable word names the digit (35 the left,
/// 36 the right) and the argument the way, 1 up and anything else down.
pub(crate) const DIGIT_HANDLER: u16 = 109;
const LEFT_DIGIT: u16 = 35;
const RIGHT_DIGIT: u16 = 36;
/// The play button's handler.
pub(crate) const PLAY: u16 = 117;
/// The erase button's handler, and the one before it that stops the ticking.
pub(crate) const ERASE: u16 = 118;
pub(crate) const ERASE_STOP: u16 = 199;
/// The imager's `INIT` handler, which starts the water's movie, and its `EXIT`
/// handler, which does nothing.
pub(crate) const IMAGER_INIT: u16 = 208;
pub(crate) const IMAGER_EXIT: u16 = 312;

/// The flag bit of a hotspot whose image list is drawn.
const DRAWS_IMAGES: u16 = 1;

/// The picture the imager shows for a selection, by the recordings erased: 0 none, or
/// the recording's place in [`RECORDINGS`] from 1.
fn picture(selection: u16, erased: u16) -> u16 {
    RECORDINGS
        .iter()
        .position(|&s| s == selection)
        .filter(|&i| erased & (1 << i) == 0)
        .map_or(0, |i| u16::try_from(i).expect("four recordings") + 1)
}

/// Var 51, the imager's picture, from the selection and the recordings erased.
pub(crate) fn picture_var(s: &[u16]) -> u16 {
    picture(s[0], s[1])
}

/// Var 34, what the dock's cards show over the imager, from the selection, the imager
/// on and the recordings erased: the mountain or the water while on, else nothing.
pub(crate) fn shown(s: &[u16]) -> u16 {
    match picture(s[0], s[2]) {
        p @ (MOUNTAIN | WATER) if s[1] == 1 => p,
        _ => 0,
    }
}

/// Var 45, the imager showing the water, from the same.
pub(crate) fn showing_water(s: &[u16]) -> u16 {
    u16::from(shown(s) == WATER)
}

/// Var 35, the image of the left digit: the digit less one, 9 for 0.
pub(crate) fn left_digit(s: &[u16]) -> u16 {
    (s[0] / 10 + 9) % 10
}

/// Var 36, the image of the right digit, as the left.
pub(crate) fn right_digit(s: &[u16]) -> u16 {
    (s[0] % 10 + 9) % 10
}

/// Selections for which `holds`.
fn selections(holds: impl Fn(u16) -> bool) -> BTreeSet<u16> {
    (0..SELECTIONS).filter(|&s| holds(s)).collect()
}

/// A digit button, by the variable word that names the digit and the way: the digit
/// one step up or down, stopping at 9 and at 0, the imager off and the erase button's
/// light out. `None` for a word that names no digit.
pub(crate) fn digit_cases(digit: u16, up: bool) -> Option<Vec<Case>> {
    let (step, place): (u16, fn(u16) -> u16) = match digit {
        LEFT_DIGIT => (10, |s| s / 10),
        RIGHT_DIGIT => (1, |s| s % 10),
        _ => return None,
    };
    let moves = selections(|s| if up { place(s) < 9 } else { place(s) > 0 });
    let stays = selections(|s| !moves.contains(&s));
    let reset = [Write::Set(ON, 0), Write::Set(ARMED, 0)];
    let turn = if up {
        Write::Add(SELECTION, step)
    } else {
        Write::Subtract(SELECTION, step)
    };
    let case = |set, writes: Vec<Write>| Case {
        when: vec![(SELECTION, set)],
        writes,
        to: None,
    };
    Some(vec![
        case(moves, [turn].into_iter().chain(reset).collect()),
        case(stays, reset.to_vec()),
    ])
}

/// The play button: the mountain and the water turn on or off; any other picture,
/// which the game plays as a movie, shows the imager again.
pub(crate) fn play_cases() -> Vec<Case> {
    vec![
        Case {
            when: vec![(PICTURE, [MOUNTAIN, WATER].into())],
            writes: vec![Write::Toggle(ON)],
            to: None,
        },
        Case {
            when: vec![(PICTURE, [0, 3, 4].into())],
            writes: Vec::new(),
            to: Some(IMAGER),
        },
    ]
}

/// The erase button: a first press lights it; a second erases the selected recording,
/// if there is one not yet erased, turns the imager off and puts the light out.
pub(crate) fn erase_cases() -> Vec<Case> {
    let armed = (ARMED, one(1));
    let done = [Write::Set(ON, 0), Write::Set(ARMED, 0)];
    let mut cases = vec![Case {
        when: vec![(ARMED, one(0))],
        writes: vec![Write::Set(ARMED, 1)],
        to: None,
    }];
    for (i, &selection) in RECORDINGS.iter().enumerate() {
        let bit = 1 << i;
        let erased = |set: bool| -> BTreeSet<u16> {
            (0..ERASED_VALUES)
                .filter(|e| (e & bit != 0) == set)
                .collect()
        };
        let when = |set: bool| -> When {
            vec![
                armed.clone(),
                (SELECTION, one(selection)),
                (ERASED, erased(set)),
            ]
        };
        cases.push(Case {
            when: when(false),
            writes: [Write::AddBit(ERASED, bit)]
                .into_iter()
                .chain(done)
                .collect(),
            to: None,
        });
        cases.push(Case {
            when: when(true),
            writes: done.to_vec(),
            to: None,
        });
    }
    cases.push(Case {
        when: vec![armed, (SELECTION, selections(|s| !RECORDINGS.contains(&s)))],
        writes: done.to_vec(),
        to: None,
    });
    cases
}

/// `stack` with the panel's erase button drawn lit by [`ARMED`], if it has the panel:
/// in the game its handler draws the button's second image while the sequence ticks,
/// and the data names no variable for it. `None` if the stack has no erase button.
pub(crate) fn with_erase_light(stack: &Stack) -> Option<Stack> {
    if stack.name != "myst" {
        return None;
    }
    let panel = stack.cards.get(&PANEL)?;
    let hotspot = panel.hotspots.get(ERASE_HOTSPOT)?;
    let Ok(Action::Switch { branches, rest, .. }) = &hotspot.action else {
        return None;
    };
    let calls_erase = branches.iter().any(|b| {
        entries(b)
            .iter()
            .any(|e| e.opcode == Opcode::Handler(ERASE))
    });
    if !calls_erase || rest.len() < 2 || rest[1] != ARMED_VALUES {
        return None;
    }
    let mut card: Card = panel.clone();
    let hotspot = &mut card.hotspots[ERASE_HOTSPOT];
    hotspot.record.flags |= DRAWS_IMAGES;
    if let Ok(Action::Switch { rest, .. }) = &mut hotspot.action {
        rest[0] = ARMED;
    }
    let mut out = stack.clone();
    out.cards.insert(PANEL, card);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    fn effect_on(cases: &[Case], selection: u16, number: u16) -> Option<(Vec<Write>, &Case)> {
        let holding: Vec<&Case> = cases
            .iter()
            .filter(|c| {
                c.when
                    .iter()
                    .all(|(n, set)| *n != number || set.contains(&selection))
            })
            .collect();
        let [case] = holding.as_slice() else {
            return None;
        };
        Some((case.writes.clone(), case))
    }

    #[test]
    fn the_digits_step_and_stop_at_their_ends() {
        for (digit, up, step) in [
            (35, true, 10),
            (35, false, 10),
            (36, true, 1),
            (36, false, 1),
        ] {
            let cases = digit_cases(digit, up).unwrap();
            for selection in 0..SELECTIONS {
                let (writes, _) = effect_on(&cases, selection, SELECTION).unwrap();
                let place = if step == 10 {
                    selection / 10
                } else {
                    selection % 10
                };
                let moves = if up { place < 9 } else { place > 0 };
                assert_eq!(
                    writes.len(),
                    if moves { 3 } else { 2 },
                    "{digit} {selection}"
                );
                assert!(writes.contains(&Write::Set(ON, 0)));
                assert!(writes.contains(&Write::Set(ARMED, 0)));
            }
        }
        assert!(digit_cases(37, true).is_none());
    }

    #[test]
    fn the_pictures_follow_the_selection_and_what_is_erased() {
        assert_eq!(picture_var(&[40, 0]), 1);
        assert_eq!(picture_var(&[67, 0]), 2);
        assert_eq!(picture_var(&[8, 0]), 3);
        assert_eq!(picture_var(&[47, 0]), 4);
        assert_eq!(picture_var(&[47, 8]), 0);
        assert_eq!(picture_var(&[12, 0]), 0);
        assert_eq!(shown(&[67, 1, 0]), 2);
        assert_eq!(shown(&[67, 0, 0]), 0);
        assert_eq!(shown(&[67, 1, 2]), 0);
        assert_eq!(shown(&[8, 1, 0]), 0);
        assert_eq!(showing_water(&[67, 1, 0]), 1);
        // The digits' images at the selection the game starts at, as catalogued.
        assert_eq!((left_digit(&[67]), right_digit(&[67])), (5, 6));
        assert_eq!((left_digit(&[5]), right_digit(&[50])), (9, 9));
    }

    #[test]
    fn erasing_needs_a_second_press() {
        let cases = erase_cases();
        // Every state is in exactly one case.
        for armed in 0..ARMED_VALUES {
            for selection in 0..SELECTIONS {
                for erased in 0..ERASED_VALUES {
                    let value = |n: u16| match n {
                        ARMED => armed,
                        SELECTION => selection,
                        ERASED => erased,
                        _ => unreachable!(),
                    };
                    let holding: Vec<&Case> = cases
                        .iter()
                        .filter(|c| c.when.iter().all(|(n, set)| set.contains(&value(*n))))
                        .collect();
                    let [case] = holding.as_slice() else {
                        panic!("{armed} {selection} {erased}: {} cases", holding.len())
                    };
                    let erases = case
                        .writes
                        .iter()
                        .any(|w| matches!(w, Write::AddBit(ERASED, _)));
                    let recording = picture(selection, erased) != 0;
                    assert_eq!(erases, armed == 1 && recording);
                    assert_eq!(case.writes.contains(&Write::Set(ARMED, 1)), armed == 0);
                }
            }
        }
    }

    #[test]
    fn the_state_is_the_catalogue_s() {
        assert_eq!(lookup("myst", SELECTION).unwrap().values, SELECTIONS);
        assert_eq!(lookup("myst", ERASED).unwrap().values, ERASED_VALUES);
        assert_eq!(lookup("myst", ON).unwrap().values, 2);
        assert_eq!(
            lookup("myst", ARMED).unwrap().life(),
            Some(crate::Life::Card)
        );
    }
}
