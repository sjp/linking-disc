//! Myst Island's generator and its circuit breakers as the disc carries them. In the
//! game the generator room's ten buttons each add their weight to the voltage while
//! down; past a limit, one of the two breakers on the way to the rocket trips, chosen at
//! random, and the rocket has no power until the voltage is back under the limit and
//! the tripped breaker's lever is thrown. The rocket has the right power only at one
//! voltage. On the disc each button toggles as in the game, and the breaker that trips
//! is fixed by the button that takes the voltage past the limit: a button of the left
//! column trips the breaker nearest the generator room, one of the right column the
//! breaker nearest the rocket. Each lever is a button shown while it can reset its
//! breaker. The generator's card shows the buttons at rest and the dials, and each
//! button has a close-up, a copy of the card that draws only that button, where it is
//! pressed; elsewhere a button's hotspot shows its close-up. The weights,
//! the limit and the right voltage are here as plain facts. `docs/puzzles.md` (Myst
//! Island: the generator and the circuit breakers) describes the design.

use ld_mohawk::{Action, Opcode, ScriptEntry};

use crate::actions::{Band, Case, ControlButton, Write};
use crate::clock::one;
use crate::{Card, Stack};

/// The generator room's card, with the buttons and the dials.
pub(crate) const GENERATOR: u16 = 4297;
/// The buttons, by their image switches' variables (52 to 61): the first five the left
/// column, top to bottom, the others the right.
pub(crate) const BUTTONS: [u16; 10] = [52, 53, 54, 55, 56, 57, 58, 59, 60, 61];
/// The buttons down, catalogue number 1119: a bit per button, in the order of
/// [`BUTTONS`].
pub(crate) const DOWN: u16 = 1119;
/// The voltage, 1131: the sum of the weights of the buttons down.
pub(crate) const VOLTAGE: u16 = 1131;
const VOLTAGES: u16 = 100;
/// The tripped breaker, 1120: 0 none, 1 the one nearest the generator room, 2 the one
/// nearest the rocket.
pub(crate) const TRIPPED: u16 = 1120;
/// The weight each button adds to the voltage, in the order of [`BUTTONS`].
const WEIGHTS: [u16; 10] = [10, 7, 8, 16, 5, 1, 2, 22, 19, 9];
/// The highest voltage the breakers take, which is also the voltage that gives the
/// rocket the right power.
const LIMIT: u16 = 59;
/// The breakers' levers, by the variable their image switch shows, 93 for the breaker
/// nearest the generator room and 94 for the one nearest the rocket: the value of
/// [`TRIPPED`] for each.
const BREAKERS: [(u16, u16); 2] = [(93, 1), (94, 2)];
/// The dials: the voltage's two digits and the rocket's, and the two needles. The
/// close-ups draw them at rest.
const DIALS: [u16; 6] = [62, 63, 64, 65, 96, 97];
/// The close-ups of the buttons, in the order of [`BUTTONS`]: copies of the generator's
/// card, numbered as the card followed by the button's place from 0.
pub(crate) const CLOSE_UPS: [u16; 10] = [
    42970, 42971, 42972, 42973, 42974, 42975, 42976, 42977, 42978, 42979,
];

/// The buttons' handler. The engine finds the button by the image switch of the hotspot
/// that calls it; the disc's copies of the card name it in the handler's variable word.
pub(crate) const BUTTON_HANDLER: u16 = 120;
/// The card's `INIT` handler, which moves the needles towards the voltage, and its
/// `EXIT` handler, which puts them there.
pub(crate) const ROOM_INIT: u16 = 210;
pub(crate) const ROOM_EXIT: u16 = 307;
/// The breakers' levers, by their mouse-down, drag and mouse-up handlers.
pub(crate) const BREAKER_LEVER: [u16; 3] = [141, 142, 143];

/// Var 44, the rocket's power, from the voltage and the tripped breaker: 0 none (a
/// breaker tripped, or no voltage), 1 the wrong power, 2 the right power.
pub(crate) fn rocket_power(s: &[u16]) -> u16 {
    match (s[0], s[1]) {
        (_, 1..) | (0, _) => 0,
        (LIMIT, 0) => 2,
        _ => 1,
    }
}

/// Var 49, the generator running, from the voltage.
pub(crate) fn running(s: &[u16]) -> u16 {
    u16::from(s[0] > 0)
}

/// Vars 62 and 63, the voltage's tens and units, and var 96, its needle: the engine
/// moves them towards the voltage, the disc shows the voltage itself.
pub(crate) fn tens(s: &[u16]) -> u16 {
    s[0] / 10
}

pub(crate) fn units(s: &[u16]) -> u16 {
    s[0] % 10
}

pub(crate) fn needle(s: &[u16]) -> u16 {
    s[0] / 4
}

/// The voltage that reaches the rocket, from the voltage and the tripped breaker: none
/// past the limit or with a breaker tripped.
fn to_rocket(s: &[u16]) -> u16 {
    if s[0] > LIMIT || s[1] != 0 { 0 } else { s[0] }
}

/// Vars 64, 65 and 97, the rocket's dial, from the voltage and the tripped breaker.
pub(crate) fn rocket_tens(s: &[u16]) -> u16 {
    to_rocket(s) / 10
}

pub(crate) fn rocket_units(s: &[u16]) -> u16 {
    to_rocket(s) % 10
}

pub(crate) fn rocket_needle(s: &[u16]) -> u16 {
    to_rocket(s) / 4
}

/// Voltages from `low` to `high`, within the range.
fn voltages(low: u16, high: u16) -> std::collections::BTreeSet<u16> {
    (low..=high.min(VOLTAGES - 1)).collect()
}

/// A button, by the variable its image switch shows: it goes down, adding its weight to
/// the voltage, or up, taking it off; if the voltage is then past the limit, the
/// breaker of the button's column trips. `None` for any other variable.
pub(crate) fn button_cases(button: u16) -> Option<Vec<Case>> {
    let place = BUTTONS.iter().position(|&b| b == button)?;
    let weight = WEIGHTS[place];
    let bit = 1 << place;
    let trips = if place < 5 { 1 } else { 2 };
    let case = |down: u16, from: (u16, u16), mut writes: Vec<Write>, over: bool| {
        if over {
            writes.push(Write::Set(TRIPPED, trips));
        }
        Case {
            when: vec![(button, one(down)), (VOLTAGE, voltages(from.0, from.1))],
            writes,
            to: None,
        }
    };
    let press = vec![Write::AddBit(DOWN, bit), Write::Add(VOLTAGE, weight)];
    let lift = vec![Write::Subtract(DOWN, bit), Write::Subtract(VOLTAGE, weight)];
    let top = VOLTAGES - 1;
    Some(vec![
        case(0, (0, LIMIT - weight), press.clone(), false),
        case(0, (LIMIT - weight + 1, top - weight), press, true),
        case(1, (weight, LIMIT + weight), lift.clone(), false),
        case(1, (LIMIT + weight + 1, top), lift, true),
    ])
}

/// A breaker's lever, by the variable its image switch shows: with its breaker tripped
/// and the voltage back within the limit, it resets the breaker. `None` for any other
/// variable.
pub(crate) fn breaker_buttons(breaker: u16) -> Option<Vec<ControlButton>> {
    let &(_, tripped) = BREAKERS.iter().find(|b| b.0 == breaker)?;
    Some(vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![Case {
            when: vec![(TRIPPED, one(tripped)), (VOLTAGE, voltages(0, LIMIT))],
            writes: vec![Write::Set(TRIPPED, 0)],
            to: None,
        }],
    }])
}

/// The variables a card of the generator draws at rest: the generator's card the
/// buttons, a close-up the other buttons and the dials; `None` for any other card.
pub(crate) fn at_rest(card: u16) -> Option<Vec<u16>> {
    if card == GENERATOR {
        return Some(BUTTONS.to_vec());
    }
    let place = CLOSE_UPS.iter().position(|&c| c == card)?;
    Some(
        BUTTONS
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != place)
            .map(|(_, &b)| b)
            .chain(DIALS)
            .collect(),
    )
}

/// The place among [`BUTTONS`] of the button a hotspot is: an image switch on its
/// variable whose one branch calls [`BUTTON_HANDLER`].
fn button_of(hotspot: &crate::Hotspot) -> Option<usize> {
    let Ok(Action::Switch { branches, rest, .. }) = &hotspot.action else {
        return None;
    };
    let [Action::Script(script)] = branches.as_slice() else {
        return None;
    };
    script
        .entries
        .iter()
        .any(|e| e.opcode == Opcode::Handler(BUTTON_HANDLER))
        .then(|| BUTTONS.iter().position(|&b| Some(&b) == rest.first()))
        .flatten()
}

/// `stack` with the close-ups of the generator's buttons, if it has the generator: each
/// a copy of the generator's card. On a close-up, its own button's hotspot names the
/// button to the handler and presses it, and the ways out lead back to the generator's
/// card, where the dials are; any other button's hotspot, there or on the generator's
/// card, only shows that button's close-up. A card that pressed every button would
/// read them all together with the voltage its dials show, more combinations than a
/// scene is tried in. `None` if the stack has no button to press.
pub(crate) fn with_close_ups(stack: &Stack) -> Option<Stack> {
    if stack.name != "myst" {
        return None;
    }
    let generator = stack.cards.get(&GENERATOR)?;
    if !generator.hotspots.iter().any(|h| button_of(h).is_some()) {
        return None;
    }
    let shown = |card: &Card, place: Option<usize>| {
        let mut card = card.clone();
        for hotspot in &mut card.hotspots {
            if place.is_some() && hotspot.record.go_to_card().is_some() {
                hotspot.record.destination = GENERATOR;
                continue;
            }
            let Some(button) = button_of(hotspot) else {
                continue;
            };
            let Ok(Action::Switch { branches, .. }) = &mut hotspot.action else {
                continue;
            };
            let [Action::Script(script)] = branches.as_mut_slice() else {
                continue;
            };
            if Some(button) == place {
                for entry in &mut script.entries {
                    if entry.opcode == Opcode::Handler(BUTTON_HANDLER) {
                        entry.var = BUTTONS[button];
                    }
                }
            } else {
                script.entries = vec![ScriptEntry {
                    target: None,
                    opcode: Opcode::ChangeCard,
                    var: 0,
                    args: vec![CLOSE_UPS[button], 0],
                    tail: None,
                }];
            }
        }
        card
    };
    let mut out = stack.clone();
    out.cards.insert(GENERATOR, shown(generator, None));
    for (place, &id) in CLOSE_UPS.iter().enumerate() {
        let mut card = shown(generator, Some(place));
        card.id = id;
        out.cards.insert(id, card);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup;

    /// The buttons down and the voltage they give.
    fn sum(down: u16) -> u16 {
        (0..10)
            .filter(|i| down & (1 << i) != 0)
            .map(|i| WEIGHTS[i])
            .sum()
    }

    /// The state after pressing button `place`, in the state of the buttons down, the
    /// voltage and the tripped breaker, by the button's one case that holds.
    fn press(place: usize, (down, voltage, tripped): (u16, u16, u16)) -> (u16, u16, u16) {
        let cases = button_cases(BUTTONS[place]).unwrap();
        let holding: Vec<&Case> = cases
            .iter()
            .filter(|c| {
                c.when.iter().all(|(n, set)| match *n {
                    VOLTAGE => set.contains(&voltage),
                    n => set.contains(&u16::from(down & (1 << (n - 52)) != 0)),
                })
            })
            .collect();
        let [case] = holding.as_slice() else {
            panic!("{place} {down}: {} cases", holding.len())
        };
        let (mut down, mut voltage, mut tripped) = (down, voltage, tripped);
        for write in &case.writes {
            match *write {
                Write::AddBit(DOWN, bit) => down += bit,
                Write::Subtract(DOWN, bit) => down -= bit,
                Write::Add(VOLTAGE, w) => voltage += w,
                Write::Subtract(VOLTAGE, w) => voltage -= w,
                Write::Set(TRIPPED, t) => tripped = t,
                other => panic!("{other:?}"),
            }
        }
        (down, voltage, tripped)
    }

    #[test]
    fn the_buttons_keep_the_voltage_and_trip_a_breaker_past_the_limit() {
        for down in 0..1024u16 {
            for tripped in 0..3 {
                for place in 0..10 {
                    let (after, voltage, now) = press(place, (down, sum(down), tripped));
                    assert_eq!(after, down ^ (1 << place));
                    assert_eq!(voltage, sum(after));
                    let expected = match (voltage > LIMIT, place < 5) {
                        (false, _) => tripped,
                        (true, true) => 1,
                        (true, false) => 2,
                    };
                    assert_eq!(now, expected, "{down} {place}");
                }
            }
        }
    }

    #[test]
    fn the_rocket_has_the_right_power_only_at_the_limit_with_no_breaker_tripped() {
        let mut right = 0;
        for down in 0..1024u16 {
            let voltage = sum(down);
            for tripped in 0..3 {
                let power = rocket_power(&[voltage, tripped]);
                let expected = match (voltage, tripped) {
                    (0, _) | (_, 1..) => 0,
                    (59, 0) => 2,
                    _ => 1,
                };
                assert_eq!(power, expected);
                right += usize::from(power == 2);
            }
        }
        assert!(right > 0);
        assert_eq!(rocket_tens(&[59, 0]), 5);
        assert_eq!(rocket_units(&[60, 0]), 0);
        assert_eq!(rocket_needle(&[40, 1]), 0);
        assert_eq!((tens(&[87]), units(&[87]), needle(&[87])), (8, 7, 21));
    }

    #[test]
    fn a_lever_resets_only_its_own_breaker_within_the_limit() {
        for (breaker, tripped) in BREAKERS {
            let [lever] = breaker_buttons(breaker).unwrap().try_into().unwrap();
            let [case] = lever.cases.try_into().unwrap();
            assert_eq!(case.when[0], (TRIPPED, one(tripped)));
            assert_eq!(case.when[1], (VOLTAGE, voltages(0, LIMIT)));
            assert_eq!(case.writes, vec![Write::Set(TRIPPED, 0)]);
        }
        assert!(breaker_buttons(95).is_none());
    }

    #[test]
    fn each_card_of_the_generator_draws_only_its_own_button() {
        assert_eq!(at_rest(GENERATOR).unwrap().len(), 10);
        let close_up = at_rest(42973).unwrap();
        assert_eq!(close_up.len(), 15);
        assert!(!close_up.contains(&55) && close_up.contains(&96));
        assert_eq!(at_rest(4298), None);
    }

    #[test]
    fn the_state_is_the_catalogue_s() {
        assert_eq!(lookup("myst", DOWN).unwrap().values, 1024);
        assert_eq!(lookup("myst", VOLTAGE).unwrap().values, VOLTAGES);
        assert_eq!(lookup("myst", TRIPPED).unwrap().values, 3);
        assert_eq!(WEIGHTS.iter().sum::<u16>(), VOLTAGES - 1);
    }
}
