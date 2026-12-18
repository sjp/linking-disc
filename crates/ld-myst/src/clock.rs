//! Myst Island's clock tower as the disc carries it: the wheels that set the clock and
//! the button that raises the bridge to the tower, and the gears inside the tower with
//! their weight and levers. In the game the wheels turn while the mouse is held on them
//! and a lever turns the middle gear once more while it is held; on the disc each wheel
//! steps the clock once per press, and each lever has a button to pull it and one to
//! pull and hold it. The tower's face is drawn at twelve o'clock from every card that
//! shows it, and the time is read on a close-up of each hand, a copy of the shore's
//! card that draws only that hand's time, which a press of its wheel shows. The
//! answers the engine holds are here as plain facts. `docs/puzzles.md` (Myst Island:
//! the clock tower) describes the design.

use std::collections::BTreeSet;

use ld_mohawk::{Action, Opcode};

use crate::actions::{Band, Case, ControlButton, When, Write};
use crate::handlers::control_handlers;
use crate::{Hotspot, Stack};

/// The clock's hour (0 for twelve o'clock, then 1 to 11) and its minute in steps of
/// five minutes (0 to 11), catalogue numbers 1111 and 1112.
pub(crate) const HOUR: u16 = 1111;
pub(crate) const MINUTE: u16 = 1112;
/// The bridge to the clock tower raised, var 12.
pub(crate) const BRIDGE: u16 = 12;
/// The time the engine raises the bridge at: two o'clock and forty minutes.
const ANSWER_HOUR: u16 = 2;
const ANSWER_MINUTE: u16 = 8;
/// The values of the hour and the minute.
const CLOCK_VALUES: u16 = 12;

/// The minute and hour wheels: their mouse-down, drag and mouse-up handlers.
pub(crate) const MINUTE_WHEEL: [u16; 3] = [186, 187, 188];
pub(crate) const HOUR_WHEEL: [u16; 3] = [189, 187, 188];
/// The button under the clock.
pub(crate) const CLOCK_BUTTON: u16 = 116;

/// The shore facing the clock tower, which shows its face, and the card of the wheels
/// and the button.
pub(crate) const SHORE: u16 = 4003;
pub(crate) const WHEELS: u16 = 4006;
/// The clock's time as the face's image list reads it, var 43: hour times 12 plus the
/// minute's step.
pub(crate) const TIME: u16 = 43;
/// The wheels' picture, var 37.
const WHEELS_PICTURE: u16 = 37;
/// The face as the hands' close-ups draw it, catalogue numbers 1196 and 1197: the hour
/// on the hour, and twelve o'clock and the minute. Not the engine's.
pub(crate) const HOUR_FACE: u16 = 1196;
pub(crate) const MINUTE_FACE: u16 = 1197;
/// The close-ups of the hour hand and the minute hand: copies of the shore's card,
/// numbered as the card followed by the hand's place.
pub(crate) const CLOSE_UPS: [u16; 2] = [40030, 40031];

/// The gears, from the top, each in one of three positions; and the weight, 0 at the
/// top to [`WEIGHT_BOTTOM`] on the floor. Catalogue numbers 1113 to 1116, the card's
/// own: on entering the card they start at 0, where the gears' `INIT` handler puts
/// them (see [`GEARS_OPEN`]).
pub(crate) const TOP_GEAR: u16 = 1113;
pub(crate) const MIDDLE_GEAR: u16 = 1114;
pub(crate) const BOTTOM_GEAR: u16 = 1115;
pub(crate) const WEIGHT: u16 = 1116;
/// The steps the weight goes down before it reaches the floor.
pub(crate) const WEIGHT_BOTTOM: u16 = 9;
/// The gears open, var 40. While it is 1 the gears are where the engine opens them
/// and the weight is on the floor, which the disc keeps with the gears and the weight
/// at 0; while it is 0, the gears' values are their positions, 0 for the one the gears
/// start at when wound up.
pub(crate) const GEARS_OPEN: u16 = 40;
/// The positions, top to bottom, that open the gears, on the same scale.
pub(crate) const ANSWER_GEARS: [u16; 3] = [2, 2, 1];
pub(crate) const GEAR_VALUES: u16 = 3;

/// The gears' levers, each by its mouse-down, drag and mouse-up handlers: the left
/// lever turns the top and the middle gears, the right the middle and the bottom ones.
pub(crate) const LEFT_LEVER: [u16; 3] = [126, 144, 127];
pub(crate) const RIGHT_LEVER: [u16; 3] = [126, 145, 127];
/// The lever that winds the weight back up.
pub(crate) const RESET_LEVER: [u16; 3] = [138, 139, 140];
/// The gears' `INIT` and `EXIT` handlers.
pub(crate) const GEARS_INIT: u16 = 212;
pub(crate) const GEARS_EXIT: u16 = 302;

pub(crate) fn one(value: u16) -> BTreeSet<u16> {
    BTreeSet::from([value])
}

fn all_but(value: u16, values: u16) -> BTreeSet<u16> {
    (0..values).filter(|&v| v != value).collect()
}

/// Conditions that do not overlap, together holding exactly when not every one of
/// `parts` (each a number and its value) holds.
pub(crate) fn not_all(parts: &[(u16, u16, u16)]) -> Vec<When> {
    (0..parts.len())
        .map(|i| {
            let mut when: When = parts[..i].iter().map(|&(n, v, _)| (n, one(v))).collect();
            let (n, v, values) = parts[i];
            when.push((n, all_but(v, values)));
            when
        })
        .collect()
}

/// A wheel on `card`: one press steps the clock's hour or minute, going round from the
/// last to the first, and on the wheels' card then shows the hand's close-up.
pub(crate) fn wheel_buttons(card: u16, number: u16) -> Vec<ControlButton> {
    let to = (card == WHEELS).then(|| close_up(number)).flatten();
    vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![Case {
            when: Vec::new(),
            writes: vec![Write::Turn(number, 1)],
            to,
        }],
    }]
}

/// The close-up of the hand `number` (the hour or the minute) steps.
fn close_up(number: u16) -> Option<u16> {
    match number {
        HOUR => Some(CLOSE_UPS[0]),
        MINUTE => Some(CLOSE_UPS[1]),
        _ => None,
    }
}

/// The face's image as the hour's close-up draws it: the hour, the minute hand at
/// twelve.
pub(crate) fn hour_face(s: &[u16]) -> u16 {
    s[0] * CLOCK_VALUES
}

/// The face's image as the minute's close-up draws it: twelve o'clock and the minute.
pub(crate) fn minute_face(s: &[u16]) -> u16 {
    s[0]
}

/// What a card draws at rest: a hand's close-up the bridge and the wheels' picture,
/// every other card of Myst Island the face, which so shows twelve o'clock.
pub(crate) fn at_rest(card: u16) -> Option<Vec<u16>> {
    if CLOSE_UPS.contains(&card) {
        Some(vec![BRIDGE, WHEELS_PICTURE])
    } else {
        Some(vec![TIME])
    }
}

/// An image switch, by its kind; enabled, in a hotspot's flags.
const IMAGE_SWITCH: u16 = 8;
const ENABLED: u16 = 2;

/// The control handlers of a hotspot, if it is a control.
fn handlers_of(hotspot: &Hotspot) -> Option<[u16; 3]> {
    match &hotspot.action {
        Ok(Action::Switch { rest, .. }) => control_handlers(rest),
        _ => None,
    }
}

/// Whether every card a hotspot's scripts change to is the wheels' card, and they do
/// nothing else.
fn only_to_wheels(hotspot: &Hotspot) -> bool {
    hotspot.action.as_ref().is_ok_and(|a| {
        let entries: Vec<_> = a.scripts().iter().flat_map(|s| s.entries.iter()).collect();
        !entries.is_empty()
            && entries
                .iter()
                .all(|e| e.opcode == Opcode::ChangeCard && e.args.first() == Some(&WHEELS))
    })
}

/// `stack` with the close-ups of the clock's hands, if it has the shore and the
/// wheels: each a copy of the shore's card whose face draws only that hand's time,
/// the hour on the hour or twelve o'clock and the minute, with a button over the face
/// that steps the hand as its wheel does; every way out of it shows the wheels' card,
/// and its other hotspots (the way onto the bridge) are left out. `None` if the stack
/// has no such cards.
pub(crate) fn with_close_ups(stack: &Stack) -> Option<Stack> {
    if stack.name != "myst" {
        return None;
    }
    let shore = stack.cards.get(&SHORE)?;
    let wheels = stack.cards.get(&WHEELS)?;
    let next = shore.hotspots.iter().map(Hotspot::index).max().unwrap_or(0) + 1;
    let mut out = stack.clone();
    for ((handlers, face), &id) in [(HOUR_WHEEL, HOUR_FACE), (MINUTE_WHEEL, MINUTE_FACE)]
        .into_iter()
        .zip(&CLOSE_UPS)
    {
        let wheel = wheels
            .hotspots
            .iter()
            .find(|h| handlers_of(h) == Some(handlers))?;
        let mut card = shore.clone();
        card.id = id;
        let mut over = None;
        for hotspot in &mut card.hotspots {
            let record = &mut hotspot.record;
            if record.kind == IMAGE_SWITCH
                && let Ok(Action::Switch { rest, .. }) = &mut hotspot.action
                && rest.first() == Some(&TIME)
            {
                rest[0] = face;
                over = Some(record.rect);
            } else if record.go_to_card().is_some() {
                record.destination = WHEELS;
            } else if !only_to_wheels(hotspot) {
                hotspot.record.flags &= !ENABLED;
            }
        }
        let mut button = wheel.clone();
        button.record.index = next;
        button.record.rect = over?;
        card.hotspots.push(button);
        out.cards.insert(id, card);
    }
    Some(out)
}

/// The button under the clock: with the bridge down and the clock at the engine's time
/// it raises the bridge; with the bridge up and the clock at any other time it lowers
/// it. States that no case covers change nothing.
pub(crate) fn clock_button_cases() -> Vec<Case> {
    let mut cases = vec![Case {
        when: vec![
            (BRIDGE, one(0)),
            (HOUR, one(ANSWER_HOUR)),
            (MINUTE, one(ANSWER_MINUTE)),
        ],
        writes: vec![Write::Set(BRIDGE, 1)],
        to: None,
    }];
    for mut when in not_all(&[
        (HOUR, ANSWER_HOUR, CLOCK_VALUES),
        (MINUTE, ANSWER_MINUTE, CLOCK_VALUES),
    ]) {
        when.insert(0, (BRIDGE, one(1)));
        cases.push(Case {
            when,
            writes: vec![Write::Set(BRIDGE, 0)],
            to: None,
        });
    }
    cases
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
            HOUR | MINUTE => CLOCK_VALUES,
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
    fn the_button_raises_the_bridge_only_at_the_engine_s_time() {
        let cases = clock_button_cases();
        let clock = |bridge, hour, minute| {
            BTreeMap::from([(BRIDGE, bridge), (HOUR, hour), (MINUTE, minute)])
        };
        for hour in 0..12 {
            for minute in 0..12 {
                let right = (hour, minute) == (2, 8);
                let raised = apply(&cases, &clock(0, hour, minute)).map(|s| s[&BRIDGE]);
                assert_eq!(raised, right.then_some(1), "{hour} {minute}");
                let lowered = apply(&cases, &clock(1, hour, minute)).map(|s| s[&BRIDGE]);
                assert_eq!(lowered, (!right).then_some(0), "{hour} {minute}");
            }
        }
        let [wheel] = wheel_buttons(WHEELS, HOUR).try_into().unwrap();
        assert_eq!(
            apply(&wheel.cases, &clock(0, 11, 0)).unwrap()[&HOUR],
            0,
            "the hour goes round"
        );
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
            (HOUR, CLOCK_VALUES),
            (MINUTE, CLOCK_VALUES),
            (TOP_GEAR, GEAR_VALUES),
            (MIDDLE_GEAR, GEAR_VALUES),
            (BOTTOM_GEAR, GEAR_VALUES),
            (WEIGHT, WEIGHT_BOTTOM + 1),
            (BRIDGE, 2),
            (GEARS_OPEN, 2),
        ] {
            assert_eq!(lookup("myst", n).unwrap().values, values, "{n}");
        }
    }
}
