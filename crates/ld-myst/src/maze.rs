//! Selenitic's maze runner as the disc carries it. In the game the runner is a car on a
//! track through a maze, driven from its cockpit (card 1191) with four buttons: forward,
//! left, right and back. The engine keeps where the car is as one of 290 positions: one
//! for each of eight headings at each of 36 places in the maze, and two more for the
//! stations at the maze's entry and its exit. A move plays a movie in the cockpit's
//! window and takes the car to the position the engine's table gives for it; turning
//! left or right stays at the place and changes the heading, while forward and back go
//! along the track to another place, or nowhere where the track has no way. The
//! window, the compass and the buttons' lights show where the car can go. The door
//! button inside the car (card 1177) opens the door onto the station when the car is at
//! the entry or the exit, and does nothing elsewhere.
//!
//! On the disc the cockpit is one scene, whose buttons each make one move of the
//! engine's table: a look for each position, with a button for each move that leads
//! somewhere. The table is here as plain facts, in our own form: for each place, its
//! ways forward and the way back. Until movies and sound come, a move shows the cockpit
//! at the new position, and the hint button plays nothing. `docs/puzzles.md`
//! (Selenitic: the maze runner) describes the design.

use ld_mohawk::ScriptEntry;

use crate::actions::{Case, Write};
use crate::clock::one;

/// The door open at the entry and at the exit, which the door button inside the car
/// shows.
const AT_ENTRY: u16 = 1179;
const AT_EXIT: u16 = 1180;

/// The car's position, catalogue number 1100: a place's heading (the place times 8,
/// plus the heading), or the entry or the exit.
pub(crate) const POSITION: u16 = 1100;
pub(crate) const POSITIONS: u16 = 290;
pub(crate) const ENTRY: u16 = 288;
pub(crate) const EXIT: u16 = 289;
/// The places in the maze, each with eight headings.
const PLACES: u16 = 36;
const HEADINGS: u16 = 8;

/// The moves, as the variable word of the move handler names them.
const FORWARD: u16 = 0;
const LEFT: u16 = 1;
const RIGHT: u16 = 2;
const BACK: u16 = 3;

/// The move handler, named by its move; the hint button's; the door button's; and the
/// cockpit's `INIT` handlers, which only note the cockpit's parts.
const MOVE: u16 = 100;
const HINT: u16 = 101;
const DOOR_BUTTON: u16 = 110;
const COCKPIT_INIT: [u16; 5] = [200, 201, 202, 205, 206];

/// A place in the maze and a heading there, as the engine's table has them; the places
/// 36 and 37 stand for the entry and the exit, which have no heading.
type Way = (u8, u8);
const ENTRY_PLACE: u8 = 36;
const EXIT_PLACE: u8 = 37;

/// The ways forward from each place: the heading the car must face, and the place and
/// heading it arrives at. A heading not listed has no way forward. The engine's table
/// also has a way forward at heading 6 of places 26, 27, 29, 30, 31, 32, 34 and 35, to
/// heading 0 of the same place; but its forward light, which reads whether the window
/// shows a way on, is off there and it has no movie for it, so the game never makes
/// that move, and it is left out.
const WAYS_FORWARD: [&[(u8, u8, u8)]; PLACES as usize] = [
    &[(0, 1, 0)],
    &[(4, 0, 4), (6, 2, 6)],
    &[(0, 3, 0), (2, 1, 2)],
    &[(0, 14, 0), (2, 4, 2), (4, 2, 4)],
    &[(0, 15, 0), (2, 5, 2), (6, 3, 6)],
    &[(1, 17, 7), (4, 6, 4), (6, 4, 6)],
    &[(0, 5, 0), (2, 18, 2), (4, 7, 4)],
    &[(0, 6, 0), (3, 21, 3), (6, 8, 4)],
    &[(0, 7, 2), (5, 9, 5)],
    &[(1, 8, 1), (2, 23, 2), (4, 24, 4), (6, 10, 6)],
    &[(2, 9, 2), (4, 26, 4), (5, 28, 5), (7, 11, 7)],
    &[(1, 12, 1), (3, 10, 3), (6, 31, 6)],
    &[(0, 13, 2), (5, 11, 5), (7, 33, 7)],
    &[(3, EXIT_PLACE, 0), (6, 12, 4)],
    &[(4, 3, 4)],
    &[(4, 4, 4)],
    &[(4, 17, 4)],
    &[(0, 16, 0), (3, 5, 5)],
    &[(5, 19, 5), (6, 6, 6)],
    &[(1, 18, 1)],
    &[(4, 21, 4)],
    &[(0, 20, 0), (5, 22, 5), (7, 7, 7)],
    &[(1, 21, 1)],
    &[(6, 9, 6)],
    &[(0, 9, 0)],
    &[(6, 26, 0)],
    &[(0, 10, 0), (4, 25, 2)],
    &[(0, 28, 0)],
    &[(1, 10, 1), (4, 27, 4), (6, 29, 6)],
    &[(2, 28, 2)],
    &[(2, 31, 0)],
    &[(0, 32, 0), (2, 11, 2), (4, 30, 6)],
    &[(4, 31, 4)],
    &[(0, 35, 0), (3, 12, 3), (6, 34, 6)],
    &[(2, 33, 2)],
    &[(4, 33, 4)],
];

/// Where back leads from each place, whatever the heading: the place and heading it
/// arrives at.
const WAYS_BACK: [Way; PLACES as usize] = [
    (ENTRY_PLACE, 0),
    (0, 0),
    (1, 6),
    (2, 0),
    (3, 2),
    (4, 2),
    (5, 4),
    (6, 4),
    (7, 6),
    (8, 5),
    (9, 6),
    (10, 7),
    (11, 1),
    (12, 0),
    (3, 0),
    (4, 0),
    (17, 0),
    (5, 1),
    (6, 2),
    (18, 5),
    (21, 0),
    (7, 3),
    (21, 5),
    (9, 2),
    (9, 4),
    (26, 4),
    (10, 4),
    (28, 4),
    (10, 5),
    (28, 6),
    (31, 4),
    (11, 6),
    (31, 0),
    (12, 7),
    (33, 6),
    (33, 0),
];

/// From the entry the car goes forward to the first place; from the exit, back to the
/// last place before it.
const ENTRY_FORWARD: Way = (0, 0);
const EXIT_BACK: Way = (13, 3);

/// The position of a place and heading.
fn position((place, heading): Way) -> u16 {
    match place {
        ENTRY_PLACE => ENTRY,
        EXIT_PLACE => EXIT,
        _ => u16::from(place) * HEADINGS + u16::from(heading),
    }
}

/// The position a move leads to from `from`, as the engine's table gives it: `from`
/// itself where the move leads nowhere.
pub(crate) fn next(from: u16, step: u16) -> u16 {
    let at = match from {
        ENTRY => match step {
            FORWARD => Some(ENTRY_FORWARD),
            _ => None,
        },
        EXIT => match step {
            BACK => Some(EXIT_BACK),
            _ => None,
        },
        _ => {
            let (place, heading) = (from / HEADINGS, from % HEADINGS);
            let turned = |by: u16| place * HEADINGS + (heading + by) % HEADINGS;
            return match step {
                LEFT => turned(HEADINGS - 1),
                RIGHT => turned(1),
                BACK => position(WAYS_BACK[usize::from(place)]),
                _ => WAYS_FORWARD[usize::from(place)]
                    .iter()
                    .find(|w| u16::from(w.0) == heading)
                    .map_or(from, |&(_, p, h)| position((p, h))),
            };
        }
    };
    at.map_or(from, position)
}

/// The window's picture (catalogue number 7), from the position: the entry, the exit,
/// no way forward, or a way forward.
pub(crate) fn display(values: &[u16]) -> u16 {
    match values[0] {
        ENTRY => 0,
        EXIT => 1,
        p if next(p, FORWARD) == p => 2,
        _ => 3,
    }
}

/// The compass (catalogue number 25), from the position: the heading, or none at the
/// entry and the exit.
pub(crate) fn heading(values: &[u16]) -> u16 {
    match values[0] {
        p if p < ENTRY => p % HEADINGS,
        _ => HEADINGS,
    }
}

/// Whether a move leads anywhere (catalogue numbers 31 to 33, which light the forward
/// button, the turning buttons and the back button, and let them be used), from the
/// position.
pub(crate) fn forward_allowed(values: &[u16]) -> u16 {
    u16::from(next(values[0], FORWARD) != values[0])
}
pub(crate) fn turns_allowed(values: &[u16]) -> u16 {
    u16::from(next(values[0], LEFT) != values[0])
}
pub(crate) fn back_allowed(values: &[u16]) -> u16 {
    u16::from(next(values[0], BACK) != values[0])
}

/// The cases of the maze runner's handlers: a move goes to the position the table
/// gives; the door button goes to the door open at the entry or the exit, and does
/// nothing elsewhere; the hint button's sound and the cockpit's entry change nothing
/// the disc keeps. `None` for any other handler.
pub(crate) fn handler_cases(number: u16, entry: &ScriptEntry) -> Option<Vec<Case>> {
    match number {
        MOVE => Some(move_cases(entry.var)),
        DOOR_BUTTON => Some(
            [(ENTRY, AT_ENTRY), (EXIT, AT_EXIT)]
                .into_iter()
                .map(|(at, card)| Case {
                    when: vec![(POSITION, one(at))],
                    writes: Vec::new(),
                    to: Some(card),
                })
                .collect(),
        ),
        HINT => Some(Vec::new()),
        n if COCKPIT_INIT.contains(&n) => Some(Vec::new()),
        _ => None,
    }
}

/// The cases of a move: for each change of the position, the positions it is made
/// from. A turn is a step of the position, the same from every heading but one; a move
/// forward or back sets the position the table gives.
fn move_cases(step: u16) -> Vec<Case> {
    let mut by_write: Vec<(Write, Vec<u16>)> = Vec::new();
    for from in 0..POSITIONS {
        let to = next(from, step);
        let write = match step {
            LEFT | RIGHT if to > from => Write::Add(POSITION, to - from),
            LEFT | RIGHT if to < from => Write::Subtract(POSITION, from - to),
            _ if to != from => Write::Set(POSITION, to),
            _ => continue,
        };
        match by_write.iter_mut().find(|(w, _)| *w == write) {
            Some((_, list)) => list.push(from),
            None => by_write.push((write, vec![from])),
        }
    }
    by_write
        .into_iter()
        .map(|(write, from)| Case::new(vec![(POSITION, from.into_iter().collect())], vec![write]))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet, VecDeque};

    use super::*;
    use crate::{Kind, Life, lookup};

    const MOVES: [u16; 4] = [FORWARD, LEFT, RIGHT, BACK];

    /// The positions reached from the entry, each with the move and the position it
    /// was first reached from.
    fn reached() -> BTreeMap<u16, Option<(u16, u16)>> {
        let mut seen = BTreeMap::from([(ENTRY, None)]);
        let mut queue = VecDeque::from([ENTRY]);
        while let Some(at) = queue.pop_front() {
            for step in MOVES {
                let to = next(at, step);
                if let std::collections::btree_map::Entry::Vacant(e) = seen.entry(to) {
                    e.insert(Some((at, step)));
                    queue.push_back(to);
                }
            }
        }
        seen
    }

    #[test]
    fn every_position_is_reached_from_the_entry_and_the_exit_by_a_route() {
        let seen = reached();
        assert_eq!(seen.len(), usize::from(POSITIONS));
        let mut moves = 0;
        let mut at = EXIT;
        while let Some((from, _)) = seen[&at] {
            moves += 1;
            at = from;
        }
        assert_eq!(at, ENTRY);
        assert!(moves > 20, "{moves}");
    }

    #[test]
    fn turning_stays_at_the_place_and_goes_round_the_headings() {
        for from in 0..ENTRY {
            let (left, right) = (next(from, LEFT), next(from, RIGHT));
            assert_eq!(left / HEADINGS, from / HEADINGS);
            assert_eq!(right / HEADINGS, from / HEADINGS);
            assert_eq!(next(left, RIGHT), from);
            let mut round = from;
            for _ in 0..HEADINGS {
                round = next(round, RIGHT);
            }
            assert_eq!(round, from);
        }
        for end in [ENTRY, EXIT] {
            assert_eq!((next(end, LEFT), next(end, RIGHT)), (end, end));
        }
    }

    #[test]
    fn the_ends_lead_only_into_the_maze() {
        assert_eq!(next(ENTRY, FORWARD), 0);
        assert_eq!(next(ENTRY, BACK), ENTRY);
        assert_eq!(next(EXIT, FORWARD), EXIT);
        assert_eq!(next(EXIT, BACK), 107);
        let into: Vec<u16> = (0..ENTRY)
            .filter(|&p| MOVES.iter().any(|&s| next(p, s) == EXIT))
            .collect();
        assert_eq!(into, vec![107]);
    }

    #[test]
    fn the_lights_follow_the_moves() {
        for p in 0..POSITIONS {
            let v = [p];
            assert_eq!(forward_allowed(&v) == 1, next(p, FORWARD) != p);
            assert_eq!(turns_allowed(&v) == 1, p < ENTRY);
            assert_eq!(back_allowed(&v) == 1, p != ENTRY);
            assert_eq!(heading(&v), if p < ENTRY { p % 8 } else { 8 });
            let shown = display(&v);
            assert!(shown < 4);
            assert_eq!(shown == 3, p < ENTRY && forward_allowed(&v) == 1);
        }
        assert_eq!(display(&[ENTRY]), 0);
        assert_eq!(display(&[EXIT]), 1);
    }

    #[test]
    fn forward_is_dark_at_the_engine_s_unused_ways() {
        for place in [26, 27, 29, 30, 31, 32, 34, 35] {
            let p = place * HEADINGS + 6;
            assert_eq!((next(p, FORWARD), forward_allowed(&[p])), (p, 0));
            assert_eq!(display(&[p]), 2);
        }
    }

    #[test]
    fn each_move_s_cases_make_the_table_s_move_once() {
        for step in MOVES {
            let cases = move_cases(step);
            let mut covered = BTreeSet::new();
            for case in &cases {
                let [(number, from)] = case.when.as_slice() else {
                    panic!("one condition");
                };
                assert_eq!(*number, POSITION);
                for &p in from {
                    assert!(covered.insert(p), "{step} {p}");
                    let to = match case.writes.as_slice() {
                        [Write::Set(POSITION, v)] => *v,
                        [Write::Add(POSITION, by)] => p + by,
                        [Write::Subtract(POSITION, by)] => p - by,
                        other => panic!("{other:?}"),
                    };
                    assert_eq!(to, next(p, step));
                }
            }
            let moving: BTreeSet<u16> = (0..POSITIONS).filter(|&p| next(p, step) != p).collect();
            assert_eq!(covered, moving);
        }
        // A turn is two steps, whatever the heading.
        assert_eq!(move_cases(LEFT).len(), 2);
        assert_eq!(move_cases(RIGHT).len(), 2);
    }

    #[test]
    fn the_numbers_are_the_catalogue_s() {
        let position = lookup("selen", POSITION).unwrap();
        assert_eq!(
            (position.values, position.initial, position.life()),
            (POSITIONS, ENTRY, Some(Life::Visit))
        );
        for (number, values) in [(7, 4), (25, 9), (31, 2), (32, 2), (33, 2)] {
            let entry = lookup("selen", number).unwrap();
            assert_eq!(
                (entry.kind, entry.values),
                (Kind::Computed, values),
                "{number}"
            );
        }
    }
}
