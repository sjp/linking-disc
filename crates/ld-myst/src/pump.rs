//! Stoneship's pump, and the lighthouse's chest, key and trapdoor that the draining
//! leads to, as the disc carries them. In the game the pump's three buttons (card 2185)
//! each drain one part of the island: the lighthouse, the tunnels to the brothers'
//! rooms or the tunnel to the ship's cabin, at most one at a time; pressing the button
//! of the part drained floods it again. With the lighthouse drained, the valve at the
//! foot of its chest lets the water out of the chest; shut again, and the lighthouse
//! flooded, the empty chest floats up to where it can be opened, and the key in it taken
//! to unlock the trapdoor up to the lighthouse's top. The engine keeps which part is
//! drained as one value, read as the pump's three buttons and by the pictures of the
//! lighthouse and the chest, which it computes, and its scripts step these values in
//! ways of their own (opcode 0), which are here as plain facts. The disc keeps the same
//! state and buttons. `docs/puzzles.md` (Stoneship: the pump and the lighthouse)
//! describes them.

use std::collections::BTreeSet;

use ld_mohawk::ScriptEntry;

use crate::actions::{Case, Write};

/// The part of the island drained, catalogue number 1100: none, the tunnel to the
/// ship's cabin, the tunnels to the brothers' rooms, or the lighthouse.
pub(crate) const PUMP: u16 = 1100;
pub(crate) const CABIN_TUNNEL: u16 = 1;
pub(crate) const BROTHERS_TUNNELS: u16 = 2;
pub(crate) const LIGHTHOUSE: u16 = 3;
const NONE: u16 = 0;

/// The pump's buttons, catalogue numbers 0 to 2, each 1 while its part is drained, and
/// the part each drains.
const BUTTONS: [(u16, u16); 3] = [(0, LIGHTHOUSE), (1, BROTHERS_TUNNELS), (2, CABIN_TUNNEL)];

/// The trapdoor at the top of the lighthouse's stairs: shut, open, or locked.
pub(crate) const TRAPDOOR: u16 = 5;
const LOCKED: u16 = 2;
/// The chest's valve open, the chest open, and the chest full of water.
pub(crate) const VALVE: u16 = 6;
pub(crate) const CHEST_OPEN: u16 = 7;
pub(crate) const CHEST_WATER: u16 = 10;
/// Where the key is: in the chest, held, or put down (fallen down the stairs, or left
/// in the trapdoor's lock).
pub(crate) const KEY: u16 = 8;
const IN_CHEST: u16 = 0;
const HELD: u16 = 1;
const PUT_DOWN: u16 = 2;
/// The key's picture in the chest, read as the key's button there.
const KEY_PICTURE: u16 = 11;

/// The handler that drops a held key down the lighthouse's stairs, and the chest's
/// card's entry, which marks it shut.
const KEY_FALLS: u16 = 118;
const CHEST_INIT: u16 = 207;

/// A formula: the catalogue number, the stored numbers it reads, and how.
type Formula = (u16, &'static [u16], fn(&[u16]) -> u16);

/// The values the engine computes from the pump, the chest and the key: each pump
/// button lit while its part is drained (0 to 2); the chest floating, with the
/// lighthouse flooded, its valve shut and no water in it (3); the lighthouse's picture,
/// flooded, drained or with the chest floating (4); the key's picture in the chest:
/// shut, the key held, put down elsewhere, or in the open chest (11); and whether the
/// trapdoor can be unlocked, locked with the key held (12).
pub(crate) const FORMULAS: [Formula; 7] = [
    (0, &[PUMP], |s| u16::from(s[0] == LIGHTHOUSE)),
    (1, &[PUMP], |s| u16::from(s[0] == BROTHERS_TUNNELS)),
    (2, &[PUMP], |s| u16::from(s[0] == CABIN_TUNNEL)),
    (3, &[PUMP, VALVE, CHEST_WATER], |s| u16::from(floating(s))),
    (4, &[PUMP, VALVE, CHEST_WATER], |s| match s[0] {
        LIGHTHOUSE => 1,
        _ if floating(s) => 2,
        _ => 0,
    }),
    (KEY_PICTURE, &[CHEST_OPEN, KEY], |s| match (s[0], s[1]) {
        (0, _) => 0,
        (_, HELD) => 1,
        (_, PUT_DOWN) => 2,
        _ => 3,
    }),
    (12, &[TRAPDOOR, KEY], |s| {
        u16::from(s[0] == LOCKED && s[1] == HELD)
    }),
];

/// Whether the chest floats, from the pump, the valve and the chest's water.
fn floating(s: &[u16]) -> bool {
    s[0] != LIGHTHOUSE && s[1] == 0 && s[2] == 0
}

/// The formula of a catalogue number, if it is one of these.
pub(crate) fn formula(number: u16) -> Option<Formula> {
    FORMULAS.iter().find(|f| f.0 == number).copied()
}

fn one(value: u16) -> BTreeSet<u16> {
    BTreeSet::from([value])
}

/// What the engine's step (opcode 0) of a number does: a pump button drains its part,
/// or floods it again if it is the part drained; the chest's water only runs out; the
/// key is picked up where it was put down, or put down where it was held; and the key's
/// button in the open chest takes the key or puts it back. `None` for any other number.
pub(crate) fn toggle_cases(number: u16) -> Option<Vec<Case>> {
    if let Some(&(_, part)) = BUTTONS.iter().find(|b| b.0 == number) {
        let others: BTreeSet<u16> = (NONE..=LIGHTHOUSE).filter(|&p| p != part).collect();
        return Some(vec![
            Case::new(vec![(PUMP, others)], vec![Write::Set(PUMP, part)]),
            Case::new(vec![(PUMP, one(part))], vec![Write::Set(PUMP, NONE)]),
        ]);
    }
    Some(match number {
        CHEST_WATER => vec![Case::new(Vec::new(), vec![Write::Set(CHEST_WATER, 0)])],
        KEY => vec![
            Case::new(vec![(KEY, one(HELD))], vec![Write::Set(KEY, PUT_DOWN)]),
            Case::new(vec![(KEY, one(PUT_DOWN))], vec![Write::Set(KEY, HELD)]),
        ],
        KEY_PICTURE => vec![
            Case::new(
                vec![(CHEST_OPEN, one(1)), (KEY, one(IN_CHEST))],
                vec![Write::Set(KEY, HELD)],
            ),
            Case::new(
                vec![(CHEST_OPEN, one(1)), (KEY, one(HELD))],
                vec![Write::Set(KEY, IN_CHEST)],
            ),
        ],
        _ => return None,
    })
}

/// The cases of the key's and the chest's handlers: on the lighthouse's stairs a held
/// key falls to the bottom; the chest's card's entry marks it shut. `None` for any other
/// handler.
pub(crate) fn handler_cases(number: u16, _entry: &ScriptEntry) -> Option<Vec<Case>> {
    match number {
        KEY_FALLS => Some(vec![Case::new(
            vec![(KEY, one(HELD))],
            vec![Write::Set(KEY, PUT_DOWN)],
        )]),
        CHEST_INIT => Some(vec![Case::new(Vec::new(), vec![Write::Set(CHEST_OPEN, 0)])]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(number: u16, values: &[u16]) -> u16 {
        (formula(number).unwrap().2)(values)
    }

    #[test]
    fn at_most_one_part_is_drained() {
        for pump in NONE..=LIGHTHOUSE {
            let lit = (0..3).filter(|&n| eval(n, &[pump]) == 1).count();
            assert_eq!(lit, usize::from(pump != NONE));
        }
    }

    #[test]
    fn the_chest_floats_only_empty_and_shut_in_the_flooded_lighthouse() {
        assert_eq!(eval(3, &[NONE, 0, 1]), 0);
        assert_eq!(eval(3, &[NONE, 1, 0]), 0);
        assert_eq!(eval(3, &[LIGHTHOUSE, 0, 0]), 0);
        assert_eq!(eval(3, &[CABIN_TUNNEL, 0, 0]), 1);
        assert_eq!(eval(4, &[LIGHTHOUSE, 0, 1]), 1);
        assert_eq!(eval(4, &[NONE, 0, 0]), 2);
        assert_eq!(eval(4, &[NONE, 0, 1]), 0);
    }

    #[test]
    fn the_trapdoor_unlocks_with_the_key_held() {
        assert_eq!(eval(12, &[LOCKED, HELD]), 1);
        assert_eq!(eval(12, &[LOCKED, IN_CHEST]), 0);
        assert_eq!(eval(12, &[0, HELD]), 0);
    }
}
