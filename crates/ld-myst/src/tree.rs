//! Myst Island's cabin boiler and the tree elevator as the disc carries them. In the
//! game a match is struck and the pilot lit by moving the mouse over them, the boiler's
//! valve wheels turn while the mouse is held on them, and the tree rises and sinks over
//! time with the boiler's pressure. On the disc the match and the pilot are buttons,
//! each valve wheel a button that turns it one step, and the tree moves one position
//! per press of the tree itself, on the cards that show it; inside the tree, the
//! pressure release is a button that lets the tree sink one position, no lower than the
//! island. `docs/puzzles.md` (Myst Island: the cabin boiler and the tree) describes the
//! design.

use std::collections::BTreeSet;

use crate::actions::{Band, Case, ControlButton, When, Write};

/// The match, var 70: one held, lit, or none.
pub(crate) const MATCH: u16 = 70;
const MATCH_HELD: u16 = 0;
const MATCH_LIT: u16 = 1;
pub(crate) const NO_MATCH: u16 = 2;
/// The pilot light lit, var 98: progress, kept by save codes, as with it lit the valve
/// and the tree are free play and the way to Channelwood is open.
pub(crate) const PILOT: u16 = 98;
/// The gas valve, catalogue number 1118: 0 shut to [`VALVE_OPEN`] fully open. With the
/// pilot lit it is the boiler's pressure.
pub(crate) const VALVE: u16 = 1118;
const VALVE_OPEN: u16 = 25;
/// The pressure that holds the tree where it is: above it the tree rises, below it the
/// tree sinks.
const BALANCED: u16 = 12;
/// The tree's position, var 72: 0 at the bottom, with its alcove in the chamber under
/// the island, to [`TREE_TOP`].
pub(crate) const TREE: u16 = 72;
const TREE_TOP: u16 = 12;
/// The alcove inside the tree, the card of the pressure release.
const ALCOVE: u16 = 4630;
/// The lowest position the tree sinks to while the pressure release is held, from at
/// or above it: the alcove level with the island.
const RELEASE_FLOOR: u16 = 4;

/// The boiler's valve wheels in the cabin, by their mouse-down, drag and mouse-up
/// handlers: the one that opens the valve and the one that shuts it.
pub(crate) const BOILER_OPEN: [u16; 3] = [146, 148, 149];
pub(crate) const BOILER_SHUT: [u16; 3] = [150, 148, 151];
/// The same valve's wheels in the chamber under the tree.
pub(crate) const BASEMENT_OPEN: [u16; 3] = [153, 152, 154];
pub(crate) const BASEMENT_SHUT: [u16; 3] = [155, 152, 156];
/// The pressure release inside the tree.
pub(crate) const RELEASE: [u16; 3] = [128, 167, 168];
/// The hover areas by their enter and leave handlers: the side of the matchbox, which
/// strikes a match, and the pilot, which a lit match lights.
pub(crate) const MATCHBOX: [u16; 2] = [181, 182];
pub(crate) const PILOT_LIGHT: [u16; 2] = [185, 147];
/// The matches in the cabin's safe, and the hotspot that takes one while none is held.
/// The data enables it only when the box's lid is opened, which is a picture only, so
/// the disc takes it as enabled.
pub(crate) const MATCHBOX_CARD: u16 = 4103;
pub(crate) const MATCH_HOTSPOT: u16 = 4;
/// The `INIT` handler of the cards that show the tree, whose target is the tree's
/// picture.
pub(crate) const TREE_CARD: u16 = 216;

fn one(value: u16) -> BTreeSet<u16> {
    BTreeSet::from([value])
}

fn button(cases: Vec<Case>) -> Vec<ControlButton> {
    vec![ControlButton {
        band: Band::WHOLE,
        cases,
    }]
}

fn case(when: When, writes: Vec<Write>) -> Case {
    Case {
        when,
        writes,
        to: None,
    }
}

/// The side of the matchbox: a match held is struck and burns until it lights the
/// pilot or the player leaves the cabin.
pub(crate) fn strike_buttons() -> Vec<ControlButton> {
    button(vec![case(
        vec![(MATCH, one(MATCH_HELD))],
        vec![Write::Set(MATCH, MATCH_LIT)],
    )])
}

/// The pilot: a lit match lights it, and goes out.
pub(crate) fn pilot_buttons() -> Vec<ControlButton> {
    button(vec![case(
        vec![(MATCH, one(MATCH_LIT))],
        vec![Write::Set(PILOT, 1), Write::Set(MATCH, NO_MATCH)],
    )])
}

/// A valve wheel: one step open, or one step shut, while the valve can turn that way.
pub(crate) fn valve_buttons(open: bool) -> Vec<ControlButton> {
    let (when, write) = if open {
        ((0..VALVE_OPEN).collect(), Write::Add(VALVE, 1))
    } else {
        ((1..=VALVE_OPEN).collect(), Write::Subtract(VALVE, 1))
    };
    button(vec![case(vec![(VALVE, when)], vec![write])])
}

/// The tree's picture: one position up while the pilot is lit and the pressure is
/// above the balance, one down while the pilot is out or the pressure is below it, as
/// the tree moves in the game as time passes; nothing at its ends or in balance.
pub(crate) fn wait_buttons() -> Vec<ControlButton> {
    let below_top: BTreeSet<u16> = (0..TREE_TOP).collect();
    let above_bottom: BTreeSet<u16> = (1..=TREE_TOP).collect();
    button(vec![
        case(
            vec![
                (PILOT, one(1)),
                (VALVE, (BALANCED + 1..=VALVE_OPEN).collect()),
                (TREE, below_top),
            ],
            vec![Write::Add(TREE, 1)],
        ),
        case(
            vec![
                (PILOT, one(1)),
                (VALVE, (0..BALANCED).collect()),
                (TREE, above_bottom.clone()),
            ],
            vec![Write::Subtract(TREE, 1)],
        ),
        case(
            vec![(PILOT, one(0)), (TREE, above_bottom)],
            vec![Write::Subtract(TREE, 1)],
        ),
    ])
}

/// The pressure release: held with the tree above the island, the pressure is off and
/// the tree sinks one position, no lower than the island. Below the island, holding it
/// only lets time pass, which the tree's own button gives; but with the tree there in
/// balance, which play cannot reach as the valve is outside the tree, nothing else
/// would lead anywhere, and the release shows the alcove again.
pub(crate) fn release_buttons() -> Vec<ControlButton> {
    button(vec![
        case(
            vec![(TREE, (RELEASE_FLOOR + 1..=TREE_TOP).collect())],
            vec![Write::Subtract(TREE, 1)],
        ),
        Case {
            when: vec![
                (PILOT, one(1)),
                (VALVE, one(BALANCED)),
                (TREE, (1..RELEASE_FLOOR).collect()),
            ],
            writes: Vec::new(),
            to: Some(ALCOVE),
        },
    ])
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::lookup;

    type State = BTreeMap<u16, u16>;

    fn values(n: u16) -> u16 {
        lookup("myst", n).unwrap().values
    }

    /// The state after the one case of `cases` that holds, `None` if none does.
    fn apply(buttons: &[ControlButton], state: &State) -> Option<State> {
        let [button] = buttons else {
            panic!("one button")
        };
        let mut matching = button
            .cases
            .iter()
            .filter(|c| c.when.iter().all(|(n, set)| set.contains(&state[n])));
        let case = matching.next()?;
        assert!(matching.next().is_none(), "cases overlap at {state:?}");
        let mut next = state.clone();
        for &write in &case.writes {
            match write {
                Write::Set(n, v) => next.insert(n, v),
                Write::Add(n, by) => next.insert(n, (next[&n] + by).min(values(n) - 1)),
                Write::Subtract(n, by) => next.insert(n, next[&n].saturating_sub(by)),
                other => panic!("{other:?}"),
            };
        }
        Some(next)
    }

    fn state(pilot: u16, valve: u16, tree: u16) -> State {
        BTreeMap::from([
            (MATCH, NO_MATCH),
            (PILOT, pilot),
            (VALVE, valve),
            (TREE, tree),
        ])
    }

    /// Where the tree goes as time passes in the game, from `tree` with the pressure
    /// `pressure` and no lower than `floor`.
    fn moved(pressure: u16, tree: u16, floor: u16) -> u16 {
        if pressure > BALANCED && tree < TREE_TOP {
            tree + 1
        } else if pressure < BALANCED && tree > floor {
            tree - 1
        } else {
            tree
        }
    }

    #[test]
    fn the_tree_moves_with_the_pressure_as_time_passes() {
        for pilot in 0..2 {
            for valve in 0..=VALVE_OPEN {
                for tree in 0..=TREE_TOP {
                    let from = state(pilot, valve, tree);
                    let pressure = if pilot == 1 { valve } else { 0 };
                    let to = moved(pressure, tree, 0);
                    let after = apply(&wait_buttons(), &from).map(|s| s[&TREE]);
                    assert_eq!(after, (to != tree).then_some(to), "{from:?}");
                    // Held, the release takes the pressure off from the island up.
                    let held = if tree >= RELEASE_FLOOR {
                        moved(0, tree, RELEASE_FLOOR)
                    } else {
                        tree
                    };
                    let after = apply(&release_buttons(), &from).map(|s| s[&TREE]);
                    let stuck =
                        pilot == 1 && valve == BALANCED && (1..RELEASE_FLOOR).contains(&tree);
                    let expected = (held != tree || stuck).then_some(held);
                    assert_eq!(after, expected, "{from:?}");
                }
            }
        }
    }

    #[test]
    fn the_match_lights_the_pilot_and_the_valve_turns_a_step_at_a_time() {
        let mut s = state(0, 0, 0);
        s.insert(MATCH, MATCH_HELD);
        assert_eq!(apply(&pilot_buttons(), &s), None, "not lit yet");
        let lit = apply(&strike_buttons(), &s).unwrap();
        assert_eq!(lit[&MATCH], MATCH_LIT);
        assert_eq!(apply(&strike_buttons(), &lit), None);
        let pilot = apply(&pilot_buttons(), &lit).unwrap();
        assert_eq!((pilot[&PILOT], pilot[&MATCH]), (1, NO_MATCH));
        assert_eq!(apply(&strike_buttons(), &pilot), None, "no match");

        assert_eq!(apply(&valve_buttons(false), &s), None);
        assert_eq!(apply(&valve_buttons(true), &s).unwrap()[&VALVE], 1);
        let open = state(0, VALVE_OPEN, 0);
        assert_eq!(apply(&valve_buttons(true), &open), None);
        assert_eq!(apply(&valve_buttons(false), &open).unwrap()[&VALVE], 24);
    }

    #[test]
    fn the_numbers_are_the_catalogue_s() {
        for (n, count) in [
            (MATCH, 3),
            (PILOT, 2),
            (VALVE, VALVE_OPEN + 1),
            (TREE, TREE_TOP + 1),
        ] {
            assert_eq!(values(n), count, "{n}");
        }
        // Save codes keep the pilot, which keeps the way to Channelwood open.
        let pilot = lookup("myst", PILOT).unwrap();
        assert_eq!(pilot.life(), Some(crate::Life::Progress));
    }
}
