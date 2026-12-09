//! Myst Island's clock tower gears as the disc carries them: three gears, the weight
//! that drives them and the levers that turn them. In the game a lever turns the middle
//! gear once more on its own while it is held; on the disc each lever has a button to
//! pull it and one to pull and hold it. The positions the engine opens the gears at
//! are here as a plain fact. `docs/puzzles.md` (Myst Island: the clock tower) describes
//! the design.

use std::collections::BTreeSet;

use crate::actions::{Band, Case, ControlButton, When, Write};

/// The gears, from the top, each in one of three positions; and the weight, 0 at the
/// top to [`WEIGHT_BOTTOM`] on the floor. Catalogue numbers 1113 to 1116, the card's
/// own: on entering the card they start at 0, where the gears' `INIT` handler puts
/// them (see [`GEARS_OPEN`]).
pub(crate) const TOP_GEAR: u16 = 1113;
pub(crate) const MIDDLE_GEAR: u16 = 1114;
pub(crate) const BOTTOM_GEAR: u16 = 1115;
pub(crate) const WEIGHT: u16 = 1116;
/// The steps the weight goes down before it reaches the floor.
const WEIGHT_BOTTOM: u16 = 9;
/// The gears open, var 40. While it is 1 the gears are where the engine opens them
/// and the weight is on the floor, which the disc keeps with the gears and the weight
/// at 0; while it is 0, the gears' values are their positions, 0 for the one the gears
/// start at when wound up.
pub(crate) const GEARS_OPEN: u16 = 40;
/// The positions, top to bottom, that open the gears, on the same scale.
const ANSWER_GEARS: [u16; 3] = [2, 2, 1];
const GEAR_VALUES: u16 = 3;

/// The gears' levers, each by its mouse-down, drag and mouse-up handlers: the left
/// lever turns the top and the middle gears, the right the middle and the bottom ones.
pub(crate) const LEFT_LEVER: [u16; 3] = [126, 144, 127];
pub(crate) const RIGHT_LEVER: [u16; 3] = [126, 145, 127];
/// The lever that winds the weight back up.
pub(crate) const RESET_LEVER: [u16; 3] = [138, 139, 140];
/// The gears' `INIT` and `EXIT` handlers.
pub(crate) const GEARS_INIT: u16 = 212;
pub(crate) const GEARS_EXIT: u16 = 302;

fn one(value: u16) -> BTreeSet<u16> {
    BTreeSet::from([value])
}

fn all_but(value: u16, values: u16) -> BTreeSet<u16> {
    (0..values).filter(|&v| v != value).collect()
}

/// Conditions that do not overlap, together holding exactly when not every one of
/// `parts` holds: each a number, a value it must have, and its number of values.
fn not_all(parts: &[(u16, u16, u16)]) -> Vec<When> {
    (0..parts.len())
        .map(|i| {
            let mut when: When = parts[..i].iter().map(|&(n, v, _)| (n, one(v))).collect();
            let (n, v, values) = parts[i];
            when.push((n, all_but(v, values)));
            when
        })
        .collect()
}

/// The cases of pulling a lever that turns `gear` and the middle gear, the middle gear
/// turning `middle` steps in all (two when the lever is held), and the weight going
/// down one step for each. The gears are checked once the lever is let go: at the
/// engine's positions they open, and the weight drops to the floor.
fn pull_cases(gear: u16, middle: u16) -> Vec<Case> {
    let steps = middle;
    // The lever is shown while the gears are shut and the weight can go down as far.
    let shut: When = vec![
        (GEARS_OPEN, one(0)),
        (WEIGHT, (0..=WEIGHT_BOTTOM - steps).collect()),
    ];
    let gears = [TOP_GEAR, MIDDLE_GEAR, BOTTOM_GEAR];
    let turns = |n: u16| match n {
        MIDDLE_GEAR => middle,
        _ if n == gear => 1,
        _ => 0,
    };
    // The position each gear must be in now to be at the engine's after the pull.
    let before: Vec<(u16, u16, u16)> = gears
        .iter()
        .zip(ANSWER_GEARS)
        .map(|(&n, answer)| {
            let back = turns(n) % GEAR_VALUES;
            (n, (answer + GEAR_VALUES - back) % GEAR_VALUES, GEAR_VALUES)
        })
        .collect();
    let mut opens = shut.clone();
    opens.extend(before.iter().map(|&(n, v, _)| (n, one(v))));
    let mut cases = vec![Case {
        when: opens,
        writes: vec![
            Write::Set(GEARS_OPEN, 1),
            Write::Set(TOP_GEAR, 0),
            Write::Set(MIDDLE_GEAR, 0),
            Write::Set(BOTTOM_GEAR, 0),
            Write::Set(WEIGHT, 0),
        ],
        to: None,
    }];
    let mut writes: Vec<Write> = gears
        .iter()
        .filter(|&&n| turns(n) != 0)
        .map(|&n| Write::Turn(n, turns(n)))
        .collect();
    writes.push(Write::Add(WEIGHT, steps));
    for rest in not_all(&before) {
        let mut when = shut.clone();
        when.extend(rest);
        cases.push(Case {
            when,
            writes: writes.clone(),
            to: None,
        });
    }
    cases
}

/// A gear lever's buttons, cut across it: from the top, pull it, and pull it and hold
/// it, which turns the middle gear once more on its own.
pub(crate) fn lever_buttons(gear: u16) -> Vec<ControlButton> {
    [1, 2]
        .into_iter()
        .zip(0..)
        .map(|(middle, index)| ControlButton {
            band: Band { index, of: 2 },
            cases: pull_cases(gear, middle),
        })
        .collect()
}

/// The reset lever: with the weight down, it winds the weight up, turns the gears back
/// to where they start and shuts them if they are open.
pub(crate) fn reset_buttons() -> Vec<ControlButton> {
    let start = vec![
        Write::Set(GEARS_OPEN, 0),
        Write::Set(TOP_GEAR, 0),
        Write::Set(MIDDLE_GEAR, 0),
        Write::Set(BOTTOM_GEAR, 0),
        Write::Set(WEIGHT, 0),
    ];
    let cases = vec![
        Case {
            when: vec![(GEARS_OPEN, one(1))],
            writes: start.clone(),
            to: None,
        },
        Case {
            when: vec![
                (GEARS_OPEN, one(0)),
                (WEIGHT, (1..=WEIGHT_BOTTOM).collect()),
            ],
            writes: start,
            to: None,
        },
    ];
    vec![ControlButton {
        band: Band::WHOLE,
        cases,
    }]
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::lookup;

    /// The values of the numbers the cases read and write.
    type State = BTreeMap<u16, u16>;

    fn values(n: u16) -> u16 {
        match n {
            TOP_GEAR | MIDDLE_GEAR | BOTTOM_GEAR => GEAR_VALUES,
            WEIGHT => WEIGHT_BOTTOM + 1,
            _ => 2,
        }
    }

    /// The state after the one case of `cases` that holds, `None` if none does.
    fn apply(cases: &[Case], state: &State) -> Option<State> {
        let mut matching = cases
            .iter()
            .filter(|c| c.when.iter().all(|(n, set)| set.contains(&state[n])));
        let case = matching.next()?;
        assert!(matching.next().is_none(), "cases overlap at {state:?}");
        let mut next = state.clone();
        for &write in &case.writes {
            match write {
                Write::Set(n, v) => next.insert(n, v),
                Write::Turn(n, by) => next.insert(n, (next[&n] + by) % values(n)),
                Write::Add(n, by) => next.insert(n, (next[&n] + by).min(values(n) - 1)),
                other => panic!("{other:?}"),
            };
        }
        Some(next)
    }

    fn gears(open: u16, top: u16, middle: u16, bottom: u16, weight: u16) -> State {
        BTreeMap::from([
            (GEARS_OPEN, open),
            (TOP_GEAR, top),
            (MIDDLE_GEAR, middle),
            (BOTTOM_GEAR, bottom),
            (WEIGHT, weight),
        ])
    }

    #[test]
    fn the_levers_turn_the_gears_and_open_them_at_the_engine_s_positions() {
        let [left_pull, left_hold] = lever_buttons(TOP_GEAR).try_into().unwrap();
        let [right_pull, _] = lever_buttons(BOTTOM_GEAR).try_into().unwrap();
        let start = gears(0, 0, 0, 0, 0);
        let s = apply(&left_pull.cases, &start).unwrap();
        assert_eq!(s, gears(0, 1, 1, 0, 1));
        let s = apply(&left_hold.cases, &s).unwrap();
        assert_eq!(s, gears(0, 2, 0, 0, 3));
        let s = apply(&right_pull.cases, &s).unwrap();
        assert_eq!(s, gears(0, 2, 1, 1, 4));
        // At the engine's positions once let go, the gears open, the weight on the
        // floor.
        assert_eq!(
            apply(&right_pull.cases, &gears(0, 2, 1, 0, 4)),
            Some(gears(1, 0, 0, 0, 0))
        );
        assert_eq!(
            apply(&left_hold.cases, &gears(0, 1, 0, 1, 2)),
            Some(gears(1, 0, 0, 0, 0))
        );
        // Passing through them while held is not enough.
        assert_eq!(
            apply(&left_hold.cases, &gears(0, 1, 1, 1, 2)),
            Some(gears(0, 2, 0, 1, 4))
        );
        // Open, or with the weight too low, the levers do nothing.
        assert_eq!(apply(&left_pull.cases, &gears(1, 0, 0, 0, 0)), None);
        assert_eq!(apply(&left_pull.cases, &gears(0, 0, 0, 0, 9)), None);
        assert!(apply(&left_pull.cases, &gears(0, 0, 0, 0, 8)).is_some());
        assert_eq!(apply(&left_hold.cases, &gears(0, 0, 0, 0, 8)), None);
    }

    #[test]
    fn the_reset_lever_winds_the_weight_up_and_shuts_the_gears() {
        let [reset] = reset_buttons().try_into().unwrap();
        let start = gears(0, 0, 0, 0, 0);
        assert_eq!(apply(&reset.cases, &start), None);
        assert_eq!(
            apply(&reset.cases, &gears(0, 2, 1, 0, 4)),
            Some(start.clone())
        );
        assert_eq!(apply(&reset.cases, &gears(1, 0, 0, 0, 0)), Some(start));
    }

    #[test]
    fn the_numbers_are_the_catalogue_s() {
        for (n, values) in [
            (TOP_GEAR, GEAR_VALUES),
            (MIDDLE_GEAR, GEAR_VALUES),
            (BOTTOM_GEAR, GEAR_VALUES),
            (WEIGHT, WEIGHT_BOTTOM + 1),
            (GEARS_OPEN, 2),
        ] {
            assert_eq!(lookup("myst", n).unwrap().values, values, "{n}");
        }
    }
}
