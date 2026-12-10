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
//! pressed; elsewhere a button's hotspot shows its close-up. Whether the rocket is
//! powered is kept beside the voltage for save codes, which keep the way to Selenitic:
//! loading a code with it set puts the buttons on a combination that powers the rocket.
//! The weights, the limit and the right voltage are here as plain facts. `docs/puzzles.md` (Myst
//! Island: the generator and the circuit breakers) describes the design.

use std::collections::BTreeSet;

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
/// Whether the generator powers the rocket, catalogue number 1132: 1 at the right
/// voltage with no breaker tripped. Not the engine's: the buttons and the levers keep
/// it beside the voltage, for save codes to keep the way to Selenitic.
pub(crate) const POWERED: u16 = 1132;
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

/// The buttons down, as [`DOWN`] holds them, that loading a save code with the rocket
/// powered puts the generator on: the first combination, counting the buttons as bits,
/// whose weights give the right voltage.
pub(crate) fn powering_buttons() -> u16 {
    (0..1 << BUTTONS.len())
        .find(|&down: &u16| {
            let sum: u16 = (0..BUTTONS.len())
                .filter(|&i| down & (1 << i) != 0)
                .map(|i| WEIGHTS[i])
                .sum();
            sum == LIMIT
        })
        .expect("a combination gives the right voltage")
}

/// The right voltage, which [`powering_buttons`] give.
pub(crate) const RIGHT_VOLTAGE: u16 = LIMIT;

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
fn voltages(low: u16, high: u16) -> BTreeSet<u16> {
    (low..=high.min(VOLTAGES - 1)).collect()
}

/// A button, by the variable its image switch shows: it goes down, adding its weight to
/// the voltage, or up, taking it off; if the voltage is then past the limit, the
/// breaker of the button's column trips. Either way the rocket is powered after it
/// only at the right voltage with no breaker tripped. `None` for any other variable.
pub(crate) fn button_cases(button: u16) -> Option<Vec<Case>> {
    let place = BUTTONS.iter().position(|&b| b == button)?;
    let weight = WEIGHTS[place];
    let bit = 1 << place;
    let trips = if place < 5 { 1 } else { 2 };
    let top = VOLTAGES - 1;
    // Each way the button goes: up to down or down to up, from which voltages, with
    // which changes.
    let ways = [
        (
            0,
            voltages(0, top - weight),
            [Write::AddBit(DOWN, bit), Write::Add(VOLTAGE, weight)],
        ),
        (
            1,
            voltages(weight, top),
            [Write::Subtract(DOWN, bit), Write::Subtract(VOLTAGE, weight)],
        ),
    ];
    let mut cases = Vec::new();
    for (down, from, moves) in ways {
        let after = |v: u16| if down == 0 { v + weight } else { v - weight };
        let when = |from: BTreeSet<u16>| vec![(button, one(down)), (VOLTAGE, from)];
        let writes = |more: &[Write]| moves.iter().chain(more).copied().collect::<Vec<_>>();
        let (over, within): (BTreeSet<u16>, BTreeSet<u16>) =
            from.into_iter().partition(|&v| after(v) > LIMIT);
        let (right, rest): (BTreeSet<u16>, BTreeSet<u16>) =
            within.into_iter().partition(|&v| after(v) == LIMIT);
        if !rest.is_empty() {
            cases.push(Case::new(when(rest), writes(&[Write::Set(POWERED, 0)])));
        }
        if !over.is_empty() {
            cases.push(Case::new(
                when(over),
                writes(&[Write::Set(TRIPPED, trips), Write::Set(POWERED, 0)]),
            ));
        }
        if !right.is_empty() {
            for (tripped, powered) in [(one(0), 1), ([1, 2].into(), 0)] {
                let mut when = when(right.clone());
                when.push((TRIPPED, tripped));
                cases.push(Case::new(when, writes(&[Write::Set(POWERED, powered)])));
            }
        }
    }
    Some(cases)
}

/// A breaker's lever, by the variable its image switch shows: with its breaker tripped
/// and the voltage back within the limit, it resets the breaker, which powers the
/// rocket at the right voltage. `None` for any other variable.
pub(crate) fn breaker_buttons(breaker: u16) -> Option<Vec<ControlButton>> {
    let &(_, tripped) = BREAKERS.iter().find(|b| b.0 == breaker)?;
    let reset = |low: u16, high: u16, powered: u16| {
        Case::new(
            vec![(TRIPPED, one(tripped)), (VOLTAGE, voltages(low, high))],
            vec![Write::Set(TRIPPED, 0), Write::Set(POWERED, powered)],
        )
    };
    Some(vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![reset(0, LIMIT - 1, 0), reset(LIMIT, LIMIT, 1)],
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

    /// The state of the buttons down, the voltage, the tripped breaker and the power
    /// the save code keeps.
    type Generator = (u16, u16, u16, u16);

    /// The state after the one case of `cases` that holds in `state`, or `None` if
    /// none does; a button's variable reads as its bit of the buttons down.
    fn after(cases: &[Case], state: Generator) -> Option<Generator> {
        let (mut down, mut voltage, mut tripped, mut powered) = state;
        let holding: Vec<&Case> = cases
            .iter()
            .filter(|c| {
                c.when.iter().all(|(n, set)| match *n {
                    VOLTAGE => set.contains(&voltage),
                    TRIPPED => set.contains(&tripped),
                    n => set.contains(&u16::from(down & (1 << (n - 52)) != 0)),
                })
            })
            .collect();
        let case = match holding.as_slice() {
            [] => return None,
            [case] => case,
            _ => panic!("{state:?}: {} cases", holding.len()),
        };
        for write in &case.writes {
            match *write {
                Write::AddBit(DOWN, bit) => down += bit,
                Write::Subtract(DOWN, bit) => down -= bit,
                Write::Add(VOLTAGE, w) => voltage += w,
                Write::Subtract(VOLTAGE, w) => voltage -= w,
                Write::Set(TRIPPED, t) => tripped = t,
                Write::Set(POWERED, p) => powered = p,
                other => panic!("{other:?}"),
            }
        }
        Some((down, voltage, tripped, powered))
    }

    /// Whether the rocket is powered in a state of the buttons, the voltage and the
    /// breaker.
    fn powered(voltage: u16, tripped: u16) -> u16 {
        u16::from(rocket_power(&[voltage, tripped]) == 2)
    }

    /// The state after pressing button `place`.
    fn press(place: usize, state: Generator) -> Generator {
        let cases = button_cases(BUTTONS[place]).unwrap();
        after(&cases, state).unwrap_or_else(|| panic!("{place} {state:?}: no case"))
    }

    #[test]
    fn the_buttons_keep_the_voltage_and_trip_a_breaker_past_the_limit() {
        for down in 0..1024u16 {
            for tripped in 0..3 {
                for place in 0..10 {
                    let voltage = sum(down);
                    let before = (down, voltage, tripped, powered(voltage, tripped));
                    let (after, voltage, now, power) = press(place, before);
                    assert_eq!(after, down ^ (1 << place));
                    assert_eq!(voltage, sum(after));
                    let expected = match (voltage > LIMIT, place < 5) {
                        (false, _) => tripped,
                        (true, true) => 1,
                        (true, false) => 2,
                    };
                    assert_eq!(now, expected, "{down} {place}");
                    assert_eq!(power, powered(voltage, now), "{down} {place}");
                }
            }
        }
    }

    #[test]
    fn a_loaded_save_code_powers_the_rocket_with_the_first_right_combination() {
        let down = powering_buttons();
        assert_eq!(sum(down), RIGHT_VOLTAGE);
        assert!((0..down).all(|d| sum(d) != RIGHT_VOLTAGE));
        assert_eq!(powered(sum(down), 0), 1);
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
        for (breaker, own) in BREAKERS {
            let [lever] = breaker_buttons(breaker).unwrap().try_into().unwrap();
            for voltage in 0..VOLTAGES {
                for tripped in 0..3 {
                    let state = (0, voltage, tripped, 0);
                    let next = after(&lever.cases, state);
                    if tripped == own && voltage <= LIMIT {
                        let power = powered(voltage, 0);
                        assert_eq!(next, Some((0, voltage, 0, power)));
                    } else {
                        assert_eq!(next, None);
                    }
                }
            }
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
        let powered = lookup("myst", POWERED).unwrap();
        assert_eq!(powered.values, 2);
        assert_eq!(powered.life(), Some(crate::Life::Progress));
        assert_eq!(WEIGHTS.iter().sum::<u16>(), VOLTAGES - 1);
    }
}
