//! Myst Island's cabin safe as the disc carries it. In the game the safe's card shows
//! its three dials, each turned a digit by a click, and the handle, dragged down, opens
//! the safe onto the matches when the dials show the combination the engine holds. On
//! the disc each dial is a button that turns it a digit, as a click does, and the
//! handle a button that pulls it; the safe's card shows the dials at rest, and each
//! dial has a close-up of its own, a copy of the card that draws only that dial, so
//! the card needs a still per dial digit rather than one per combination. The
//! combination is here as a plain fact. `docs/puzzles.md` (Myst Island: the cabin safe)
//! describes the design.

use ld_mohawk::{Action, Opcode, ScriptEntry};

use crate::actions::{Band, Case, ControlButton, When, Write};
use crate::clock::{not_all, one};
use crate::{Card, Stack};

/// The safe's card.
pub(crate) const SAFE: u16 = 4100;
/// The matches, which the safe opens onto.
const MATCHES: u16 = 4103;
/// The dials, left to right, each a digit 0 to 9, catalogue numbers 67 to 69. The
/// engine keeps them as one number, the left dial its hundreds; the disc keeps each
/// digit, as each dial shows it.
pub(crate) const DIALS: [u16; 3] = [67, 68, 69];
/// The combination the engine opens the safe at, by dial, left to right: 7, 2, 4.
const COMBINATION: [u16; 3] = [7, 2, 4];
const DIGITS: u16 = 10;
/// The close-ups of the dials, left to right: copies of the safe's card, numbered as
/// the card followed by the dial's place.
pub(crate) const CLOSE_UPS: [u16; 3] = [41001, 41002, 41003];

/// The handler that turns the dial its variable word names a digit on.
pub(crate) const DIAL_HANDLER: u16 = 121;
/// The handle, by its mouse-down, drag and mouse-up handlers.
pub(crate) const HANDLE: [u16; 3] = [122, 123, 124];

/// The dials a card of the safe draws at rest: the safe's card all three, a close-up
/// the other two; `None` for any other card.
pub(crate) fn at_rest(card: u16) -> Option<Vec<u16>> {
    if card == SAFE {
        return Some(DIALS.to_vec());
    }
    let place = CLOSE_UPS.iter().position(|&c| c == card)?;
    Some(
        DIALS
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != place)
            .map(|(_, &d)| d)
            .collect(),
    )
}

/// A dial: one digit on, going round from 9 to 0.
pub(crate) fn dial_cases(dial: u16) -> Vec<Case> {
    vec![Case {
        when: Vec::new(),
        writes: vec![Write::Turn(dial, 1)],
        to: None,
    }]
}

/// The handle: with the dials at the combination it opens the safe onto the matches;
/// at any other it goes back to the safe's card, as the handle springs back.
pub(crate) fn handle_buttons() -> Vec<ControlButton> {
    let parts: Vec<(u16, u16, u16)> = DIALS
        .iter()
        .zip(COMBINATION)
        .map(|(&d, v)| (d, v, DIGITS))
        .collect();
    let right: When = parts.iter().map(|&(d, v, _)| (d, one(v))).collect();
    let mut cases = vec![Case {
        when: right,
        writes: Vec::new(),
        to: Some(MATCHES),
    }];
    cases.extend(not_all(&parts).into_iter().map(|when| Case {
        when,
        writes: Vec::new(),
        to: Some(SAFE),
    }));
    vec![ControlButton {
        band: Band::WHOLE,
        cases,
    }]
}

/// The dial a hotspot turns, by the place of its variable word among [`DIALS`]: a
/// script that calls [`DIAL_HANDLER`].
fn dial_of(hotspot: &crate::Hotspot) -> Option<usize> {
    let Ok(Action::Script(script)) = &hotspot.action else {
        return None;
    };
    script
        .entries
        .iter()
        .find(|e| e.opcode == Opcode::Handler(DIAL_HANDLER))
        .and_then(|e| DIALS.iter().position(|&d| d == e.var))
}

/// `stack` with the close-ups of the safe's dials, if it has the safe: each a copy of
/// the safe's card. On the card and on every close-up, a dial's hotspot turns the dial
/// and then shows its close-up, unless it is already shown. `None` if the stack has no
/// dial to turn.
pub(crate) fn with_close_ups(stack: &Stack) -> Option<Stack> {
    if stack.name != "myst" {
        return None;
    }
    let safe = stack.cards.get(&SAFE)?;
    if !safe.hotspots.iter().any(|h| dial_of(h).is_some()) {
        return None;
    }
    let shown = |card: &Card, place: Option<usize>| {
        let mut card = card.clone();
        for hotspot in &mut card.hotspots {
            let Some(dial) = dial_of(hotspot) else {
                continue;
            };
            if Some(dial) == place {
                continue;
            }
            if let Ok(Action::Script(script)) = &mut hotspot.action {
                script.entries.push(ScriptEntry {
                    target: None,
                    opcode: Opcode::ChangeCard,
                    var: 0,
                    args: vec![CLOSE_UPS[dial], 0],
                    tail: None,
                });
            }
        }
        card
    };
    let mut out = stack.clone();
    out.cards.insert(SAFE, shown(safe, None));
    for (place, &id) in CLOSE_UPS.iter().enumerate() {
        let mut card = shown(safe, Some(place));
        card.id = id;
        out.cards.insert(id, card);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    #[test]
    fn the_handle_opens_the_safe_only_at_the_combination() {
        let [handle] = handle_buttons().try_into().unwrap();
        for value in 0..1000 {
            let digits = [value / 100, value / 10 % 10, value % 10];
            let holds: Vec<&Case> = handle
                .cases
                .iter()
                .filter(|c| {
                    c.when.iter().all(|(n, set)| {
                        let at = DIALS.iter().position(|d| d == n).unwrap();
                        set.contains(&digits[at])
                    })
                })
                .collect();
            let [case] = holds.as_slice() else {
                panic!("{value}: {} cases", holds.len())
            };
            let opens = value == 724;
            assert_eq!(case.to, Some(if opens { MATCHES } else { SAFE }), "{value}");
        }
    }

    #[test]
    fn each_card_of_the_safe_draws_only_its_own_dial() {
        assert_eq!(at_rest(SAFE), Some(vec![67, 68, 69]));
        assert_eq!(at_rest(41001), Some(vec![68, 69]));
        assert_eq!(at_rest(41003), Some(vec![67, 68]));
        assert_eq!(at_rest(4099), None);
    }

    #[test]
    fn the_dials_are_the_catalogue_s() {
        for dial in DIALS {
            let entry = lookup("myst", dial).unwrap();
            assert_eq!(entry.values, DIGITS);
            assert_eq!(entry.life(), Some(crate::Life::Card));
        }
    }
}
