//! Stoneship's generator, battery and compass rose as the disc carries them. In the
//! game the generator's handle at the top of the lighthouse (card 2161) charges a
//! battery for as long as it is held; let go, the power comes on and the battery runs
//! down in real time, the power going off when it is empty (or failing, if a tunnel's
//! side door was left open). With the power on the tunnels are lit, their side doors
//! open, and the compass rose (card 2111) works: its 32 buttons each either light the
//! ship's chamber, the one the data marks right, or make the power fail, emptying the
//! battery. While the power has failed the tunnels flash dark with an alarm.
//!
//! On the disc the handle is a button that charges the battery fully and turns the
//! power on, and the power stays on until a game event ends it: a wrong button of the
//! compass rose, which makes it fail as in the game. Nothing times it, so the battery
//! never runs out. The compass rose's buttons are the game's, each setting what its
//! handler sets. The battery's light shows whether the power is on, and the pictures
//! the power and the chamber's light give are computed from them as the engine does.
//! `docs/puzzles.md` (Stoneship: the generator and the compass rose) describes the
//! design.

use std::collections::BTreeSet;

use ld_mohawk::ScriptEntry;

use crate::actions::{Band, Case, ControlButton, Write};
use crate::pump::{BROTHERS_TUNNELS, PUMP};
use crate::variants::SCRATCH;

/// The power, catalogue number 14: off, on, or failed.
pub(crate) const POWER: u16 = 14;
pub(crate) const OFF: u16 = 0;
pub(crate) const ON: u16 = 1;
pub(crate) const FAILED: u16 = 2;
/// A side door in the tunnels open.
pub(crate) const SIDE_DOOR: u16 = 15;
/// The ship's chamber lit, which the compass rose's right button does.
pub(crate) const LIGHT: u16 = 16;
/// A brother's room's door open.
const ROOM_DOOR: u16 = 18;

/// The generator's handle, by its mouse-down, drag and mouse-up handlers.
pub(crate) const HANDLE: [u16; 3] = [108, 109, 110];
/// The compass rose's buttons' handler: its argument is 1 on the right button.
const COMPASS_BUTTON: u16 = 116;
/// The battery's card's entry handlers, which size and update its gauge, and the
/// tunnels' entry handlers, which start, keep and stop the alarm.
const GAUGE_INIT: [u16; 2] = [202, 204];
const ALARM_INIT: [u16; 3] = [203, 205, 206];

/// A formula: the catalogue number, the stored numbers it reads, and how.
type Formula = (u16, &'static [u16], fn(&[u16]) -> u16);

/// The values the engine computes from the power and the light: the tunnels to the
/// brothers' rooms, dark or lit, flooded or drained (13); a brother's room's door, shut,
/// open in the dark or open with the chamber lit (19); the tunnel to the compass rose,
/// lit with the chamber dark, lit with it lit, or dark (30); the battery's light, green
/// while the power is on (31); a side door, shut and dark, shut and lit, or open (33);
/// and the ship's cabin's door, by the card's scratch value, which its script sets as
/// it opens the door: shut, open in the dark or open with the chamber lit (36).
pub(crate) const FORMULAS: [Formula; 6] = [
    (13, &[POWER, PUMP], |s| {
        2 * u16::from(s[0] == ON) + u16::from(s[1] == BROTHERS_TUNNELS)
    }),
    (19, &[ROOM_DOOR, LIGHT], |s| match (s[0], s[1]) {
        (0, _) => 0,
        (_, 0) => 1,
        _ => 2,
    }),
    (30, &[POWER, LIGHT], |s| match (s[0], s[1]) {
        (ON, 0) => 1,
        (ON, _) => 0,
        _ => 2,
    }),
    (31, &[POWER], |s| u16::from(s[0] == ON)),
    (33, &[SIDE_DOOR, POWER], |s| match s[0] {
        0 => u16::from(s[1] == ON),
        _ => 2,
    }),
    (36, &[SCRATCH, LIGHT], |s| match (s[0], s[1]) {
        (0, _) => 0,
        (_, 0) => 1,
        _ => 2,
    }),
];

/// The formula of a catalogue number, if it is one of these.
pub(crate) fn formula(number: u16) -> Option<Formula> {
    FORMULAS.iter().find(|f| f.0 == number).copied()
}

fn one(value: u16) -> BTreeSet<u16> {
    BTreeSet::from([value])
}

/// The generator's handle: charges the battery fully, so the power comes on, whether
/// it was off or had failed.
pub(crate) fn handle_buttons() -> Vec<ControlButton> {
    vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![Case::new(
            vec![(POWER, BTreeSet::from([OFF, FAILED]))],
            vec![Write::Set(POWER, ON)],
        )],
    }]
}

/// What setting a number does beyond setting it (opcode 1): shutting the side doors,
/// which the pump's buttons do, also turns a failed power off. `None` for any other
/// number or value.
pub(crate) fn set_cases(number: u16, value: u16) -> Option<Vec<Case>> {
    (number == SIDE_DOOR && value == 0).then(|| {
        vec![
            Case::new(
                vec![(POWER, one(FAILED))],
                vec![Write::Set(SIDE_DOOR, 0), Write::Set(POWER, OFF)],
            ),
            Case::new(
                vec![(POWER, BTreeSet::from([OFF, ON]))],
                vec![Write::Set(SIDE_DOOR, 0)],
            ),
        ]
    })
}

/// The cases of the power's handlers: a compass rose button lights the ship's chamber if
/// it is the right one and makes the power fail if not; the battery's gauge and the
/// tunnels' alarm change nothing the disc keeps. `None` for any other handler.
pub(crate) fn handler_cases(number: u16, entry: &ScriptEntry) -> Option<Vec<Case>> {
    match number {
        COMPASS_BUTTON => Some(match entry.args.first() {
            Some(1) => vec![Case::new(Vec::new(), vec![Write::Set(LIGHT, 1)])],
            _ => vec![Case::new(
                Vec::new(),
                vec![Write::Set(POWER, FAILED), Write::Set(LIGHT, 0)],
            )],
        }),
        n if GAUGE_INIT.contains(&n) || ALARM_INIT.contains(&n) => Some(Vec::new()),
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
    fn the_tunnels_are_lit_only_with_the_power_on() {
        for power in [OFF, ON, FAILED] {
            for light in 0..2 {
                assert_eq!(eval(30, &[power, light]) == 2, power != ON);
            }
            assert_eq!(eval(13, &[power, BROTHERS_TUNNELS]) >= 2, power == ON);
            assert_eq!(eval(33, &[0, power]), u16::from(power == ON));
            assert_eq!(eval(33, &[1, power]), 2);
        }
    }

    #[test]
    fn the_cabin_s_door_is_drawn_open_once_opened_and_lit_with_the_chamber() {
        assert_eq!(formula(36).unwrap().1, [SCRATCH, LIGHT]);
        for light in 0..2 {
            assert_eq!(eval(36, &[0, light]), 0);
            assert_eq!(eval(36, &[1, light]), 1 + light);
        }
    }

    #[test]
    fn the_handle_turns_the_power_on() {
        let [button] = handle_buttons().try_into().unwrap();
        assert_eq!(button.cases.len(), 1);
        assert_eq!(button.cases[0].writes, [Write::Set(POWER, ON)]);
    }
}
