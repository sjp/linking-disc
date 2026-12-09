//! Myst Island's tower rotation as the disc carries it. In the game the tower is turned
//! by holding the mouse on the library's map, and snaps onto one of four positions when
//! it passes near one whose marker switch is on. On the disc the tower's state is "no
//! position" or one of the four, and a button on the map steps it to the next of these
//! whose switch is on, as the game would turn it, with "no position" after the last.
//! What the tower's cards show at each position is computed from that state, as the
//! engine computes it from the angle. `docs/puzzles.md` (Myst Island: the tower rotation)
//! describes the design.

use std::collections::BTreeSet;

use crate::StillLine;
use crate::actions::{Case, Write};

/// The tower's state, catalogue number 1100: 0 no position, else one of [`POSITIONS`],
/// numbered from 1 in the order of the key plaque that each shows (var 14).
pub(crate) const TOWER: u16 = 1100;
/// The values the disc keeps for it.
pub(crate) const TOWER_VALUES: u16 = 5;

/// The marker switches whose sites the positions are lined up with.
const CABIN_SWITCH: u16 = 2;
const DOCK_SWITCH: u16 = 4;
const GEARS_SWITCH: u16 = 6;
const ROCKET_SWITCH: u16 = 9;
/// The gears open (var 40) and the ship afloat (var 10), which change two of the views
/// from the tower's window.
pub(crate) const GEARS_OPEN: u16 = 40;
pub(crate) const SHIP_AFLOAT: u16 = 10;

/// One of the positions the game recognises.
struct Position {
    /// The marker switch that must be on for the tower to stop there.
    switch: u16,
    /// The angle the engine keeps for it, in degrees: 0 points right on the map and the
    /// angle grows clockwise. Every other angle, 0 among them, is no position.
    angle: u16,
    /// The far end of the line drawn on the map, from the tower along the angle to just
    /// past the site.
    end: (i32, i32),
}

/// The four positions, in value order: the rocket, the clock tower's gears, the dock
/// and the cabin.
const POSITIONS: [Position; 4] = [
    Position {
        switch: ROCKET_SWITCH,
        angle: 271,
        end: (384, 43),
    },
    Position {
        switch: GEARS_SWITCH,
        angle: 83,
        end: (396, 232),
    },
    Position {
        switch: DOCK_SWITCH,
        angle: 129,
        end: (307, 218),
    },
    Position {
        switch: CABIN_SWITCH,
        angle: 152,
        end: (242, 200),
    },
];

/// The marker switches whose buildings the map draws: those the positions are lined up
/// with, which tell where the tower can stop. The game draws the other four as well; on
/// the disc each building drawn doubles the map's looks, and those four would make
/// 1,280 of them, more than a titleset's menus, for nothing the tower depends on.
pub(crate) const MAP_BUILDINGS: [u16; 4] = [CABIN_SWITCH, DOCK_SWITCH, GEARS_SWITCH, ROCKET_SWITCH];

/// The tower's middle on the map, where the line starts: the middle of the tower's
/// hotspot.
const MAP_TOWER: (i32, i32) = (383, 125);
/// The line's width and colour: red, as the game draws it at a position.
const LINE_WIDTH: u32 = 3;
const LINE_COLOUR: [u8; 3] = [255, 0, 0];

/// The map's control: its mouse-down, drag and mouse-up handlers.
pub(crate) const MAP_CONTROL: [u16; 3] = [106, 107, 108];

/// The positions' values in the order the tower turns through them, by angle.
fn turning_order() -> Vec<u16> {
    let mut order: Vec<u16> = (1..=4).collect();
    order.sort_by_key(|&v| POSITIONS[usize::from(v - 1)].angle);
    order
}

/// What the map's button does: from each value, the tower goes to the first position
/// after it in turning order whose switch is on, or to no position if none is before
/// the end of the turn; from no position, to the first one whose switch is on, or
/// nowhere if every switch is off. States that no case covers change nothing.
pub(crate) fn turn_cases() -> Vec<Case> {
    let order = turning_order();
    let one = |v: u16| BTreeSet::from([v]);
    let mut cases = Vec::new();
    for from in 0..TOWER_VALUES {
        let after: Vec<u16> = match order.iter().position(|&v| v == from) {
            Some(at) => order[at + 1..].to_vec(),
            None => order.clone(),
        };
        let mut when = vec![(TOWER, one(from))];
        for &to in &after {
            let switch = POSITIONS[usize::from(to - 1)].switch;
            let mut stop = when.clone();
            stop.push((switch, one(1)));
            cases.push(Case {
                when: stop,
                writes: vec![Write::Set(TOWER, to)],
                to: None,
            });
            when.push((switch, one(0)));
        }
        if from != 0 {
            cases.push(Case {
                when,
                writes: vec![Write::Set(TOWER, 0)],
                to: None,
            });
        }
    }
    cases
}

/// The line drawn on the map with the tower in state `value`: from the tower to the
/// position's site, none at no position.
pub(crate) fn map_line(value: u16) -> Option<StillLine> {
    let position = POSITIONS.get(usize::from(value).checked_sub(1)?)?;
    Some(StillLine {
        from: MAP_TOWER,
        to: position.end,
        width: LINE_WIDTH,
        colour: LINE_COLOUR,
    })
}

/// Var 13: 1 at a position.
pub(crate) fn at_position(s: &[u16]) -> u16 {
    u16::from(s[0] != 0)
}

/// Var 14, the key plaque: the position, 0 at none.
pub(crate) fn key_plaque(s: &[u16]) -> u16 {
    s[0]
}

/// Var 15, the view from the tower's window, from the tower, the gears open and the
/// ship afloat: the rocket 1, the gears 2 (6 open), the dock's ship 3 (5 afloat), the
/// cabin's tree 4, the wall 0 at no position.
pub(crate) fn window_view(s: &[u16]) -> u16 {
    match (s[0], s[1] != 0, s[2] != 0) {
        (2, true, _) => 6,
        (3, _, true) => 5,
        (1, ..) => 1,
        (2, ..) => 2,
        (3, ..) => 3,
        (4, ..) => 4,
        _ => 0,
    }
}

/// Var 16, the view from the top of the ladder: open sky 1 at the rocket, the gears and
/// the dock, the tree 2 at the cabin, the wall 0 at no position.
pub(crate) fn ladder_view(s: &[u16]) -> u16 {
    match s[0] {
        0 => 0,
        4 => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the map's button takes the tower from `from` with the switches in `on`.
    fn turn(from: u16, on: &[u16]) -> Option<u16> {
        let value = |n: u16| {
            if n == TOWER {
                from
            } else {
                u16::from(on.contains(&n))
            }
        };
        let cases = turn_cases();
        let mut matching = cases
            .iter()
            .filter(|c| c.when.iter().all(|(n, set)| set.contains(&value(*n))));
        let case = matching.next()?;
        assert!(matching.next().is_none(), "cases overlap");
        match case.writes.as_slice() {
            [Write::Set(TOWER, to)] => Some(*to),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_tower_turns_through_the_positions_whose_switch_is_on_by_angle() {
        let all = [2, 3, 4, 5, 6, 7, 8, 9];
        // Gears 83°, dock 129°, cabin 152°, rocket 271°, then no position.
        let mut at = 0;
        let mut seen = Vec::new();
        for _ in 0..5 {
            at = turn(at, &all).unwrap();
            seen.push(at);
        }
        assert_eq!(seen, [2, 3, 4, 1, 0]);
        // Positions whose switch is off are passed over.
        assert_eq!(turn(0, &[DOCK_SWITCH, ROCKET_SWITCH]), Some(3));
        assert_eq!(turn(3, &[DOCK_SWITCH, ROCKET_SWITCH]), Some(1));
        assert_eq!(turn(1, &[DOCK_SWITCH, ROCKET_SWITCH]), Some(0));
        assert_eq!(turn(2, &[]), Some(0));
        // With every switch off, no position stays no position.
        assert_eq!(turn(0, &[3, 5, 7, 8]), None);
    }

    #[test]
    fn the_views_follow_the_position() {
        assert_eq!(
            (0..5).map(|v| at_position(&[v])).collect::<Vec<_>>(),
            [0, 1, 1, 1, 1]
        );
        assert_eq!(
            (0..5).map(|v| ladder_view(&[v])).collect::<Vec<_>>(),
            [0, 1, 1, 1, 2]
        );
        let window = |v, gears, ship| window_view(&[v, gears, ship]);
        assert_eq!((window(2, 0, 1), window(2, 1, 0)), (2, 6));
        assert_eq!((window(3, 1, 0), window(3, 0, 1)), (3, 5));
        assert_eq!(
            (window(0, 1, 1), window(1, 1, 1), window(4, 1, 1)),
            (0, 1, 4)
        );
        assert!(map_line(0).is_none());
        assert_eq!(map_line(1).unwrap().to, (384, 43));
    }
}
