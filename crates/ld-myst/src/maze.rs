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

use std::collections::BTreeSet;

use ld_mohawk::ScriptEntry;

use crate::actions::{Case, Write};
use crate::clips::ClipSpan;
use crate::clock::one;
use crate::movies::MAZE_WINDOW as WINDOW;
use crate::one_shots::{OneShot, Over, Piece, Shot, Values, pieces};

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

/// The ways forward from each place: the heading the car must face, the place and
/// heading it arrives at, and the letter the engine's names of the passage's movies give
/// it (`forw` and the letter for the way forward, `back` and the letter for the way
/// back along it). A heading not listed has no way forward. The engine's table
/// also has a way forward at heading 6 of places 26, 27, 29, 30, 31, 32, 34 and 35, to
/// heading 0 of the same place; but its forward light, which reads whether the window
/// shows a way on, is off there and it has no movie for it, so the game never makes
/// that move, and it is left out.
const WAYS_FORWARD: [&[(u8, u8, u8, u8)]; PLACES as usize] = [
    &[(0, 1, 0, b'f')],
    &[(4, 0, 4, b'f'), (6, 2, 6, b'f')],
    &[(0, 3, 0, b'o'), (2, 1, 2, b'f')],
    &[(0, 14, 0, b's'), (2, 4, 2, b'p'), (4, 2, 4, b'o')],
    &[(0, 15, 0, b'o'), (2, 5, 2, b'f'), (6, 3, 6, b'p')],
    &[(1, 17, 7, b'l'), (4, 6, 4, b'o'), (6, 4, 6, b'f')],
    &[(0, 5, 0, b'f'), (2, 18, 2, b'p'), (4, 7, 4, b's')],
    &[(0, 6, 0, b's'), (3, 21, 3, b'f'), (6, 8, 4, b'l')],
    &[(0, 7, 2, b'r'), (5, 9, 5, b's')],
    &[
        (1, 8, 1, b's'),
        (2, 23, 2, b'o'),
        (4, 24, 4, b'p'),
        (6, 10, 6, b'f'),
    ],
    &[
        (2, 9, 2, b'f'),
        (4, 26, 4, b's'),
        (5, 28, 5, b'f'),
        (7, 11, 7, b's'),
    ],
    &[(1, 12, 1, b'f'), (3, 10, 3, b's'), (6, 31, 6, b'f')],
    &[(0, 13, 2, b'r'), (5, 11, 5, b'f'), (7, 33, 7, b's')],
    &[(3, EXIT_PLACE, 0, b'e'), (6, 12, 4, b'l')],
    &[(4, 3, 4, b's')],
    &[(4, 4, 4, b'o')],
    &[(4, 17, 4, b'f')],
    &[(0, 16, 0, b'f'), (3, 5, 5, b'r')],
    &[(5, 19, 5, b'f'), (6, 6, 6, b'p')],
    &[(1, 18, 1, b'f')],
    &[(4, 21, 4, b's')],
    &[(0, 20, 0, b's'), (5, 22, 5, b'f'), (7, 7, 7, b'f')],
    &[(1, 21, 1, b'f')],
    &[(6, 9, 6, b'o')],
    &[(0, 9, 0, b'p')],
    &[(6, 26, 0, b'r')],
    &[(0, 10, 0, b's'), (4, 25, 2, b'l')],
    &[(0, 28, 0, b'o')],
    &[(1, 10, 1, b'f'), (4, 27, 4, b'o'), (6, 29, 6, b'f')],
    &[(2, 28, 2, b'f')],
    &[(2, 31, 0, b'l')],
    &[(0, 32, 0, b's'), (2, 11, 2, b'f'), (4, 30, 6, b'r')],
    &[(4, 31, 4, b's')],
    &[(0, 35, 0, b'f'), (3, 12, 3, b's'), (6, 34, 6, b'p')],
    &[(2, 33, 2, b'o')],
    &[(4, 33, 4, b'f')],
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

/// From the entry the car goes forward to the first place, along a passage of its own;
/// from the exit, back to the last place before it.
const ENTRY_FORWARD: (Way, u8) = ((0, 0), b'a');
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
            FORWARD => Some(ENTRY_FORWARD.0),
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
                    .map_or(from, |&(_, p, h, _)| position((p, h))),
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

/// The maze runner's movies, as [`movie_name`](crate::movie_name) names them: a
/// passage's way forward (`forw`) and its way back (`back`), each by the passage's
/// letter and a digit the engine picks by the forward light (for a way forward, where
/// the car arrives; for a way back, where it stands once turned round), and the turns,
/// by the forward light before and after.
pub(crate) const MOVIES: [&str; 36] = [
    "selen/forwa1",
    "selen/forwe0",
    "selen/forwf0",
    "selen/forwf1",
    "selen/forwo0",
    "selen/forwo1",
    "selen/forwp0",
    "selen/forwp1",
    "selen/forws0",
    "selen/forws1",
    "selen/forwr0",
    "selen/forwr1",
    "selen/forwl0",
    "selen/forwl1",
    "selen/backa1",
    "selen/backe1",
    "selen/backf0",
    "selen/backf1",
    "selen/backo0",
    "selen/backo1",
    "selen/backp0",
    "selen/backp1",
    "selen/backs0",
    "selen/backs1",
    "selen/backr0",
    "selen/backr1",
    "selen/backl0",
    "selen/backl1",
    "selen/left00",
    "selen/left01",
    "selen/left10",
    "selen/left11",
    "selen/right00",
    "selen/right01",
    "selen/right10",
    "selen/right11",
];

/// The hint sound of each place, its `MSND` resource: the engine plays it once the car
/// arrives at the place by a move forward or back, and again when the hint button is
/// pressed. Most places, and the stations, have none.
const HINTS: [Option<u16>; PLACES as usize] = [
    Some(2191),
    Some(8191),
    Some(2191),
    Some(1191),
    Some(1191),
    Some(5191),
    Some(5191),
    Some(8191),
    Some(7191),
    Some(8191),
    Some(4191),
    Some(3191),
    Some(2191),
    Some(6191),
    None,
    None,
    None,
    Some(2191),
    Some(7191),
    None,
    None,
    Some(7191),
    None,
    None,
    None,
    None,
    Some(5191),
    None,
    Some(5191),
    None,
    None,
    Some(5191),
    None,
    Some(8191),
    None,
    None,
];

/// The hint sound at a position, if its place has one.
pub(crate) fn hint(at: u16) -> Option<u16> {
    HINTS.get(usize::from(at / HEADINGS)).copied().flatten()
}

/// Whether the forward light is on at a position: the window shows a way on.
fn lit(p: u16) -> bool {
    next(p, FORWARD) != p
}

/// The way forward from `from`: the position it arrives at, and its passage's letter.
fn way_forward(from: u16) -> Option<(u16, u8)> {
    match from {
        ENTRY => Some((position(ENTRY_FORWARD.0), ENTRY_FORWARD.1)),
        EXIT => None,
        _ => WAYS_FORWARD[usize::from(from / HEADINGS)]
            .iter()
            .find(|w| u16::from(w.0) == from % HEADINGS)
            .map(|&(_, p, h, letter)| (position((p, h)), letter)),
    }
}

/// The movie `name`, without its folder.
fn named(name: &str) -> &'static str {
    MOVIES
        .iter()
        .find(|m| m.strip_prefix("selen/") == Some(name))
        .expect("one of the maze's movies")
}

/// The movie of a turn from `from` to `to`.
fn turn(step: u16, from: u16, to: u16) -> &'static str {
    let way = if step == LEFT { "left" } else { "right" };
    named(&format!(
        "{way}{}{}",
        u8::from(lit(from)),
        u8::from(lit(to))
    ))
}

/// The movies a move from `from` plays, one after another, as the engine plays them in
/// the window; none where the move leads nowhere. A turn plays its own; a move forward,
/// its passage's way forward. A move back first turns the car, a step at a time and the
/// shorter way round (right when both are as short), to face the heading it had on
/// coming in along the passage that back leads along, then plays that passage's way
/// back; from the exit the car goes back as it stands.
pub(crate) fn movies(from: u16, step: u16) -> Vec<&'static str> {
    let to = next(from, step);
    if to == from {
        return Vec::new();
    }
    match step {
        LEFT | RIGHT => vec![turn(step, from, to)],
        FORWARD => {
            let (to, letter) = way_forward(from).expect("a move forward has a way");
            vec![named(&format!(
                "forw{}{}",
                char::from(letter),
                u8::from(lit(to))
            ))]
        }
        _ if from == EXIT => vec![named("backe1")],
        _ => {
            let (arrives, letter) = way_forward(to).expect("back leads along a passage");
            debug_assert_eq!(arrives / HEADINGS, from / HEADINGS);
            let facing = arrives % HEADINGS;
            let right = (facing + HEADINGS - from % HEADINGS) % HEADINGS;
            let way = if right > HEADINGS / 2 { LEFT } else { RIGHT };
            let mut list = Vec::new();
            let mut at = from;
            while at % HEADINGS != facing {
                let then = next(at, way);
                list.push(turn(way, at, then));
                at = then;
            }
            list.push(named(&format!(
                "back{}{}",
                char::from(letter),
                u8::from(lit(at))
            )));
            list
        }
    }
}

/// The cockpit's card, and its hotspots: the moves forward, back, left and right, and
/// the hint button.
const COCKPIT: u16 = 1191;
const MOVE_HOTSPOTS: [(u16, u16); 4] = [(4, FORWARD), (5, BACK), (6, LEFT), (7, RIGHT)];
const HINT_BUTTON: u16 = 8;

/// The maze runner's movies and hint sounds, as the cockpit's buttons play them: each
/// move its movies ([`movies`]) in the window, over the cockpit's own picture (the
/// window dark, the compass blank as the engine blanks it while the car moves), then,
/// after a move forward or back, the hint sound of the place arrived at over the look
/// there; and the hint button the hint sound of the place over the look shown, which it
/// shows again.
pub(crate) const MAZE: [OneShot; 5] = [
    pieces(
        "selen",
        COCKPIT,
        MOVE_HOTSPOTS[0].0,
        false,
        &[POSITION],
        |b, a| move_pieces(MOVE_HOTSPOTS[0].1, b, a),
    ),
    pieces(
        "selen",
        COCKPIT,
        MOVE_HOTSPOTS[1].0,
        false,
        &[POSITION],
        |b, a| move_pieces(MOVE_HOTSPOTS[1].1, b, a),
    ),
    pieces(
        "selen",
        COCKPIT,
        MOVE_HOTSPOTS[2].0,
        false,
        &[POSITION],
        |b, a| move_pieces(MOVE_HOTSPOTS[2].1, b, a),
    ),
    pieces(
        "selen",
        COCKPIT,
        MOVE_HOTSPOTS[3].0,
        false,
        &[POSITION],
        |b, a| move_pieces(MOVE_HOTSPOTS[3].1, b, a),
    ),
    pieces(
        "selen",
        COCKPIT,
        HINT_BUTTON,
        true,
        &[POSITION],
        |before, _| {
            hint(before(POSITION))
                .map(|id| Piece::Sound {
                    id,
                    over: Over::Arrival,
                })
                .into_iter()
                .collect()
        },
    ),
];

/// What a move's button plays from the position `before` gives to the one `after`
/// gives: nothing if the move does not lead there.
fn move_pieces(step: u16, before: Values<'_>, after: Values<'_>) -> Vec<Piece> {
    let (from, to) = (before(POSITION), after(POSITION));
    if next(from, step) != to {
        return Vec::new();
    }
    let mut list: Vec<Piece> = movies(from, step)
        .into_iter()
        .map(|movie| {
            Piece::Shot(Shot {
                movie,
                left: i32::from(WINDOW.0),
                top: i32::from(WINDOW.1),
                over: Over::Picture,
                span: ClipSpan::WHOLE,
            })
        })
        .collect();
    if matches!(step, FORWARD | BACK)
        && !list.is_empty()
        && let Some(id) = hint(to)
    {
        list.push(Piece::Sound {
            id,
            over: Over::Arrival,
        });
    }
    list
}

/// The `MSND` resources of the hint sounds, as scripts name them.
pub(crate) fn hint_sounds() -> BTreeSet<u16> {
    HINTS.iter().flatten().copied().collect()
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
    fn the_moves_play_33_of_the_engine_s_36_movies() {
        let mut played = BTreeSet::new();
        for (at, _) in reached() {
            for step in MOVES {
                let list = movies(at, step);
                // A move plays something where it leads somewhere: a turn one movie, a
                // move back up to four turns and its passage.
                assert_eq!(list.is_empty(), next(at, step) == at, "{at} {step}");
                match step {
                    LEFT | RIGHT => assert!(list.len() <= 1),
                    FORWARD => assert!(list.iter().all(|m| m.contains("/forw"))),
                    _ => {
                        assert!(list.len() <= 5 && list.last().is_none_or(|m| m.contains("/back")))
                    }
                }
                played.extend(list);
            }
        }
        let unplayed: Vec<&str> = MOVIES.into_iter().filter(|m| !played.contains(m)).collect();
        assert_eq!(unplayed, ["selen/backf1", "selen/backr1", "selen/backl1"]);
        // Every movie has a length the disc knows.
        assert!(MOVIES.iter().all(|m| crate::clips::millis(m).is_some()));
    }

    #[test]
    fn a_move_forward_or_back_ends_on_the_hint_of_the_place_it_arrives_at() {
        let from = ENTRY;
        let to = next(from, FORWARD);
        let pieces = move_pieces(FORWARD, &|_| from, &|_| to);
        assert!(matches!(
            pieces.as_slice(),
            [Piece::Shot(Shot { movie: "selen/forwa1", .. }), Piece::Sound { id, over: Over::Arrival }]
                if Some(*id) == hint(to)
        ));
        // A turn plays no hint, and a button whose move does not lead to the value after
        // plays nothing.
        assert_eq!(move_pieces(LEFT, &|_| to, &|_| next(to, LEFT)).len(), 1);
        assert!(move_pieces(FORWARD, &|_| from, &|_| from).is_empty());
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
