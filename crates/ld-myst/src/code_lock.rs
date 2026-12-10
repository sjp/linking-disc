//! Mechanical's code lock as the disc carries it. In the game the lock's card shows four
//! wheels, each turned one symbol of ten on by a click, and a button that, with the
//! wheels at the symbols the engine holds, opens the staircase down to the Myst book;
//! with the staircase open, the button shuts it again. On the disc each wheel is a
//! button that turns it a symbol, as a click does, and the lock's button opens the
//! staircase at the answer and shuts it once open; the lock's card shows the wheels at
//! rest, and each wheel has a close-up of its own, a copy of the card that draws only
//! that wheel, so the card needs a still per symbol of a wheel rather than one per
//! combination. The answer is here as a plain fact. `docs/puzzles.md` (Mechanical: the
//! code lock) describes the design.

use std::collections::BTreeSet;

use ld_mohawk::{Action, Opcode};

use crate::Stack;
use crate::actions::{Band, Case, ControlButton, When, Write};
use crate::clock::{not_all, one};
use crate::safe::{controls_at_rest, with_copies};

/// The lock's card.
const LOCK: u16 = 6267;
/// The lock's button, by its place in the card's hotspots.
const BUTTON: u16 = 4;
/// The staircase down to the Myst book open, and the view of it the lock's button
/// goes to as it opens.
const STAIRCASE: u16 = 4;
const STAIRCASE_VIEW: u16 = 6264;
/// The wheels, left to right, each a symbol 0 to 9.
const WHEELS: [u16; 4] = [16, 17, 18, 19];
const SYMBOLS: u16 = 10;
/// The symbols the engine opens the staircase at, by wheel, left to right.
const ANSWER: [u16; 4] = [2, 8, 5, 1];
/// The close-ups of the wheels, left to right: copies of the lock's card, numbered as
/// the card followed by the wheel's place.
const CLOSE_UPS: [u16; 4] = [62671, 62672, 62673, 62674];

/// The wheels a card of the lock draws at rest: the lock's card all four, a close-up
/// the other three; `None` for any other card.
pub(crate) fn at_rest(card: u16) -> Option<Vec<u16>> {
    controls_at_rest(card, LOCK, &WHEELS, &CLOSE_UPS)
}

/// The cases of a toggle (opcode 0) of a wheel, which in the game turns it one symbol
/// on, going round from the last to the first; `None` for any other number.
pub(crate) fn toggle_cases(number: u16) -> Option<Vec<Case>> {
    WHEELS
        .contains(&number)
        .then(|| vec![Case::new(Vec::new(), vec![Write::Turn(number, 1)])])
}

/// The buttons that the lock gives a hotspot in place of its script, by card and
/// hotspot: the lock's button, on the lock's card and its close-ups; `None` for any
/// other.
pub(crate) fn buttons(card: u16, index: u16) -> Option<Vec<ControlButton>> {
    (index == BUTTON && (card == LOCK || CLOSE_UPS.contains(&card))).then(lock_button)
}

/// The lock's button: with the staircase shut and the wheels at the answer, it opens
/// the staircase and shows it; at any other symbols it shows the lock's card again, as
/// the button springs back; with the staircase open, it shuts it, as the game's does.
fn lock_button() -> Vec<ControlButton> {
    let shut = (STAIRCASE, one(0));
    let parts: Vec<(u16, u16, u16)> = WHEELS
        .iter()
        .zip(ANSWER)
        .map(|(&w, s)| (w, s, SYMBOLS))
        .collect();
    let right: When = std::iter::once(shut.clone())
        .chain(parts.iter().map(|&(w, s, _)| (w, one(s))))
        .collect();
    let mut cases = vec![
        Case::new(
            vec![(STAIRCASE, BTreeSet::from([1]))],
            vec![Write::Set(STAIRCASE, 0)],
        ),
        Case {
            when: right,
            writes: vec![Write::Set(STAIRCASE, 1)],
            to: Some(STAIRCASE_VIEW),
        },
    ];
    cases.extend(not_all(&parts).into_iter().map(|wrong| Case {
        when: std::iter::once(shut.clone()).chain(wrong).collect(),
        writes: Vec::new(),
        to: Some(LOCK),
    }));
    vec![ControlButton {
        band: Band::WHOLE,
        cases,
    }]
}

/// The wheel a hotspot turns, by its place in [`WHEELS`]: a script that toggles it.
fn wheel_of(hotspot: &crate::Hotspot) -> Option<usize> {
    let Ok(Action::Script(script)) = &hotspot.action else {
        return None;
    };
    script
        .entries
        .iter()
        .find(|e| e.opcode == Opcode::ToggleVariable)
        .and_then(|e| WHEELS.iter().position(|&w| w == e.var))
}

/// `stack` with the close-ups of the lock's wheels, if it is Mechanical with the lock:
/// each a copy of the lock's card. On the card and on every close-up, a wheel's hotspot
/// turns the wheel and then shows its close-up, unless it is already shown. `None` if
/// the stack has no wheel to turn.
pub(crate) fn with_close_ups(stack: &Stack) -> Option<Stack> {
    if stack.name != "mechan" {
        return None;
    }
    with_copies(stack, LOCK, &CLOSE_UPS, wheel_of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    /// The symbols of every wheel for a combination numbered 0 to 9,999, the left wheel
    /// its thousands.
    fn symbols(n: u16) -> [u16; 4] {
        [n / 1000, n / 100 % 10, n / 10 % 10, n % 10]
    }

    #[test]
    fn the_button_opens_the_staircase_only_at_the_answer_and_shuts_it_once_open() {
        let [button] = buttons(LOCK, BUTTON).unwrap().try_into().unwrap();
        for open in [0, 1] {
            for n in 0..10_000 {
                let at = symbols(n);
                let holds: Vec<&Case> = button
                    .cases
                    .iter()
                    .filter(|c| {
                        c.when.iter().all(|(v, set)| {
                            let value = match WHEELS.iter().position(|w| w == v) {
                                Some(place) => at[place],
                                None => open,
                            };
                            set.contains(&value)
                        })
                    })
                    .collect();
                let [case] = holds.as_slice() else {
                    panic!("{open} {n}: {} cases", holds.len())
                };
                if open == 1 {
                    assert_eq!((case.to, &case.writes[..]), (None, &[Write::Set(4, 0)][..]));
                } else if at == ANSWER {
                    assert_eq!(case.to, Some(STAIRCASE_VIEW));
                    assert_eq!(case.writes, vec![Write::Set(STAIRCASE, 1)]);
                } else {
                    assert_eq!((case.to, case.writes.len()), (Some(LOCK), 0), "{n}");
                }
            }
        }
    }

    #[test]
    fn only_the_lock_s_button_is_redesigned() {
        assert!(buttons(LOCK, BUTTON).is_some());
        assert!(buttons(CLOSE_UPS[2], BUTTON).is_some());
        assert!(buttons(LOCK, 0).is_none());
        assert!(buttons(STAIRCASE_VIEW, BUTTON).is_none());
    }

    #[test]
    fn a_wheel_turns_one_symbol() {
        for wheel in WHEELS {
            let [case] = toggle_cases(wheel).unwrap().try_into().unwrap();
            assert_eq!(case.writes, vec![Write::Turn(wheel, 1)]);
        }
        assert!(toggle_cases(STAIRCASE).is_none());
    }

    #[test]
    fn each_card_of_the_lock_draws_only_its_own_wheel() {
        assert_eq!(at_rest(LOCK), Some(vec![16, 17, 18, 19]));
        assert_eq!(at_rest(62671), Some(vec![17, 18, 19]));
        assert_eq!(at_rest(62674), Some(vec![16, 17, 18]));
        assert_eq!(at_rest(6264), None);
    }

    #[test]
    fn the_wheels_are_the_catalogue_s() {
        for wheel in WHEELS {
            assert_eq!(lookup("mechan", wheel).unwrap().values, SYMBOLS);
        }
    }
}
