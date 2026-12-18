//! D'ni's ending with Atrus as the disc carries it. In the game, entering Atrus's room
//! (card 5014) starts his scene, which decides the ending once: with the white page
//! held he asks for it, otherwise he finds the player came without it, the bad ending.
//! The page given into his hand, once he holds it out, he leaves; about a minute later
//! he comes back, the good ending, having put every page in both brothers' books. The
//! Myst book on his desk can be looked at once the ending is decided against the player
//! or for them, and links home only after the good ending. The engine keeps the ending
//! as one value (var 106, shared by every age) and reads it as D'ni's own numbers.
//!
//! On the disc the scene is a chain of states, each with its movies
//! ([`story`](crate::story)): entering the room decides the ending as the game does; the hand is a button while Atrus asks,
//! which gives him the page; and while he is away the same button stands for the wait,
//! bringing him back. `docs/puzzles.md` (D'ni: the ending with Atrus) describes the
//! design.

use std::collections::BTreeSet;

use ld_mohawk::ScriptEntry;

use crate::actions::{Case, Write};
use crate::state::{BLUE_PAGES, BOOKS_GONE, ENDING, HELD_PAGE, RED_PAGES, WHITE_PAGE};

/// The ending (var 106): not decided, Atrus asks for the white page, Atrus is away
/// with it, the player came without it, and the good ending (the books gone).
pub(crate) const NOT_DECIDED: u16 = 0;
pub(crate) const ASKING: u16 = 1;
pub(crate) const AWAY: u16 = 2;
pub(crate) const WITHOUT_PAGE: u16 = 3;
pub(crate) const GOOD: u16 = BOOKS_GONE;

/// The handlers: the hand, Atrus's scene started by the room's `INIT`, and the room's
/// two `EXIT` handlers, which do nothing.
const HAND: u16 = 101;
const SCENE: u16 = 200;
const NOTHING: [u16; 2] = [100, 300];

/// A brother's book with every bit set: the five age pages, the fireplace page and
/// "complete". The game sets the six pages; "complete" follows from the five, and a
/// save code gives it back with them.
const EVERY_PAGE: u16 = 127;

/// A formula: the catalogue number, the stored numbers it reads, and how.
type Formula = (u16, &'static [u16], fn(&[u16]) -> u16);

/// The values the engine computes from the ending: Atrus gone from his desk while he
/// is away (0), and the Myst book on the desk: not to be used, looked at without a
/// link after the bad ending, or linking home after the good one (1).
pub(crate) const FORMULAS: [Formula; 2] = [
    (0, &[ENDING], |s| u16::from(s[0] == AWAY)),
    (1, &[ENDING], |s| match s[0] {
        GOOD => 2,
        WITHOUT_PAGE => 1,
        _ => 0,
    }),
];

/// The formula of a catalogue number, if it is one of these.
pub(crate) fn formula(number: u16) -> Option<Formula> {
    FORMULAS.iter().find(|f| f.0 == number).copied()
}

fn one(value: u16) -> BTreeSet<u16> {
    BTreeSet::from([value])
}

/// The cases of D'ni's handlers, `None` for any other: entering the room decides an
/// ending not yet decided by the page held; the hand takes the white page while Atrus
/// asks for it, and while he is away stands for the wait, after which he is back, the
/// books gone and every page in both. The room's exits do nothing.
pub(crate) fn handler_cases(number: u16, _entry: &ScriptEntry) -> Option<Vec<Case>> {
    Some(match number {
        SCENE => vec![
            Case::new(
                vec![(ENDING, one(NOT_DECIDED)), (HELD_PAGE, one(WHITE_PAGE))],
                vec![Write::Set(ENDING, ASKING)],
            ),
            Case::new(
                vec![
                    (ENDING, one(NOT_DECIDED)),
                    (HELD_PAGE, (0..WHITE_PAGE).collect()),
                ],
                vec![Write::Set(ENDING, WITHOUT_PAGE)],
            ),
        ],
        HAND => vec![
            Case::new(
                vec![(ENDING, one(ASKING))],
                vec![Write::Set(ENDING, AWAY), Write::Set(HELD_PAGE, 0)],
            ),
            Case::new(
                vec![(ENDING, one(AWAY))],
                vec![
                    Write::Set(ENDING, GOOD),
                    Write::Set(RED_PAGES, EVERY_PAGE),
                    Write::Set(BLUE_PAGES, EVERY_PAGE),
                ],
            ),
        ],
        n if NOTHING.contains(&n) => Vec::new(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(number: u16, values: &[u16]) -> u16 {
        (formula(number).unwrap().2)(values)
    }

    #[test]
    fn the_book_links_home_only_after_the_good_ending() {
        let book: Vec<u16> = (NOT_DECIDED..=GOOD).map(|e| eval(1, &[e])).collect();
        assert_eq!(book, [0, 0, 0, 1, 2]);
        let gone: Vec<u16> = (NOT_DECIDED..=GOOD).map(|e| eval(0, &[e])).collect();
        assert_eq!(gone, [0, 0, 1, 0, 0]);
    }
}
