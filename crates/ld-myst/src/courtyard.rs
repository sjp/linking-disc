//! Myst Island's courtyard boxes and the sunken ship as the disc carries it. In the game
//! each of eight boxes around the courtyard shows its symbol while the pointer is over
//! it, and a click opens or shuts it; after each click the engine compares the boxes
//! open with an answer it holds, and raises the ship if they match and sinks it if they
//! do not. On the disc each box is always shown, and a button opens or shuts it and
//! makes the same check. The answer is here as a plain fact. `docs/puzzles.md` (Myst
//! Island: the courtyard boxes and the ship) describes the design.

use std::collections::BTreeSet;

use crate::actions::{Case, Write};
use crate::tower::SHIP_AFLOAT;

/// The boxes, one bit each of the boxes open: catalogue numbers 26 to 33, the bit of
/// each its number less 26. Each reads 1 while its box is shut and 2 while it is open.
pub(crate) const FIRST_BOX: u16 = 26;
pub(crate) const LAST_BOX: u16 = 33;
/// The boxes open, one bit per box.
pub(crate) const OPEN: u16 = 1107;
const OPEN_VALUES: u16 = 1 << (LAST_BOX - FIRST_BOX + 1);
/// What a box reads as, shut and open.
pub(crate) const SHUT_BOX: u16 = 1;
const OPEN_BOX: u16 = 2;

/// A box's bit of the boxes open.
pub(crate) const fn bit(number: u16) -> u16 {
    1 << (number - FIRST_BOX)
}

/// The boxes open that raise the ship, as the engine holds it: the leaf (27), the snake
/// (30) and the beetle (31), the three constellations the observatory shows at the
/// dates the clues name; every other box shut.
pub(crate) const ANSWER: u16 = bit(27) | bit(30) | bit(31);

/// The handler that, after a box is opened or shut, raises or sinks the ship.
pub(crate) const CHECK: u16 = 105;
/// The hover area over a box, by its enter and leave handlers: shows and hides it.
pub(crate) const HOVER: [u16; 2] = [183, 184];
/// The box card's entry, which only remembers the box's sound.
pub(crate) const BOX_INIT: u16 = 201;

/// Opening or shutting the box of catalogue number `number`: its bit set while it is
/// shut, cleared while it is open. `None` for any other number.
pub(crate) fn toggle_cases(number: u16) -> Option<Vec<Case>> {
    if !(FIRST_BOX..=LAST_BOX).contains(&number) {
        return None;
    }
    let bit = bit(number);
    Some(vec![
        Case::new(
            vec![(number, BTreeSet::from([SHUT_BOX]))],
            vec![Write::AddBit(OPEN, bit)],
        ),
        Case::new(
            vec![(number, BTreeSet::from([OPEN_BOX]))],
            vec![Write::Subtract(OPEN, bit)],
        ),
    ])
}

/// The check after a box is opened or shut: the ship afloat exactly while the boxes open
/// are the answer. The engine raises the ship only if it is sunk and sinks it only if
/// it is afloat, which leaves the same.
pub(crate) fn check_cases() -> Vec<Case> {
    let others: BTreeSet<u16> = (0..OPEN_VALUES).filter(|&v| v != ANSWER).collect();
    vec![
        Case::new(
            vec![(OPEN, BTreeSet::from([ANSWER]))],
            vec![Write::Set(SHIP_AFLOAT, 1)],
        ),
        Case::new(vec![(OPEN, others)], vec![Write::Set(SHIP_AFLOAT, 0)]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_three_boxes_open() {
        assert_eq!(ANSWER, 0b0011_0010);
        assert_eq!(ANSWER.count_ones(), 3);
    }

    #[test]
    fn a_box_flips_its_own_bit() {
        let cases = toggle_cases(30).unwrap();
        assert_eq!(cases[0].writes, [Write::AddBit(OPEN, 16)]);
        assert_eq!(cases[1].writes, [Write::Subtract(OPEN, 16)]);
        assert!(toggle_cases(25).is_none() && toggle_cases(34).is_none());
    }

    #[test]
    fn the_check_covers_every_value_once() {
        let cases = check_cases();
        let mut seen = BTreeSet::new();
        for case in &cases {
            for &v in &case.when[0].1 {
                assert!(seen.insert(v));
            }
        }
        assert_eq!(seen.len(), usize::from(OPEN_VALUES));
    }
}
