//! Mechanical's elevator rotation as the disc carries it. In the game a lever in the
//! fortress's elevator room turns a cog for as long as it is held, faster the further it
//! is pulled, and each full turn of the cog turns the elevator one step of ten round its
//! shaft; the elevator's door opens onto the walkway at one of the ten. On the disc the
//! lever is one button that turns the elevator one step, going round from the last to
//! the first, and the cog is drawn at rest. The step the door opens at is here as a
//! plain fact. `docs/puzzles.md` (Mechanical: the elevator rotation) describes the
//! design.

use crate::actions::{Band, Case, ControlButton, Write};

/// The elevator's rotation, a step 0 to 9.
pub(crate) const ROTATION: u16 = 11;
/// The step the engine opens the elevator's door at.
const DOOR_STEP: u16 = 4;

/// The lever, by its mouse-down, drag and mouse-up handlers.
pub(crate) const LEVER: [u16; 3] = [106, 107, 108];
/// The elevator room's `INIT` handler: it keeps the step's sound and puts the cog at
/// rest, which the disc always shows it at.
pub(crate) const ROOM_INIT: u16 = 204;

/// The elevator's door open (catalogue number 7), from the rotation.
pub(crate) fn door_open(values: &[u16]) -> u16 {
    u16::from(values[0] == DOOR_STEP)
}

/// The lever: one button that turns the elevator one step.
pub(crate) fn lever_buttons() -> Vec<ControlButton> {
    vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![Case::new(Vec::new(), vec![Write::Turn(ROTATION, 1)])],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_door_opens_at_one_step_only() {
        let open: Vec<u16> = (0..10).filter(|&s| door_open(&[s]) == 1).collect();
        assert_eq!(open, vec![DOOR_STEP]);
    }

    #[test]
    fn the_lever_turns_the_elevator_one_step() {
        let buttons = lever_buttons();
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0].cases[0].writes, vec![Write::Turn(ROTATION, 1)]);
    }
}
