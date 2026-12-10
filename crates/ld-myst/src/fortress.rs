//! Mechanical's fortress rotation as the disc carries it. In the game the room at the
//! top of the fortress has two levers: one speeds up the gears that turn the whole
//! fortress, for as long as it is held, the other brakes them, and the fortress settles
//! on whichever of four directions it is nearest when the gears stop; which direction
//! it faces decides where the stairs out of it lead. A simulator on the island runs the
//! same levers on a hologram and keeps nothing. On the disc the speed lever is one
//! button that turns the fortress on to the next direction, going round from the last
//! to the first, and the brake, as the simulator's levers, does nothing of its own. The
//! direction at which the doorways show the big cog is here as a plain fact.
//! `docs/puzzles.md` (Mechanical: the fortress rotation) describes the design.

use crate::actions::{Band, Case, ControlButton, Write};

/// The fortress's direction, 0 to 3.
pub(crate) const DIRECTION: u16 = 5;
/// The direction at which the fortress's doorways show the big cog.
const COG_DIRECTION: u16 = 0;

/// The speed lever and the brake, by their mouse-down, drag and mouse-up handlers.
pub(crate) const SPEED_LEVER: [u16; 3] = [109, 110, 111];
pub(crate) const BRAKE: [u16; 3] = [112, 113, 114];
/// The rotation room's `INIT` handler: it shows the gears at the direction and runs
/// the levers' simulation, which the disc does with the speed lever's button.
pub(crate) const ROOM_INIT: u16 = 205;

/// The simulator's speed lever and brake, as the room's.
pub(crate) const SIMULATOR_LEVERS: [[u16; 3]; 2] = [[115, 116, 117], [118, 119, 120]];
/// The simulator's `INIT` handlers: one keeps its start-up movie, the other plays it
/// and runs the levers' simulation on the hologram. Neither keeps anything.
pub(crate) const SIMULATOR_INIT: [u16; 2] = [206, 209];

/// The doorways show the big cog (catalogue number 6), from the direction.
pub(crate) fn cog_shown(values: &[u16]) -> u16 {
    u16::from(values[0] == COG_DIRECTION)
}

/// The speed lever: one button that turns the fortress to the next direction.
pub(crate) fn speed_lever_buttons() -> Vec<ControlButton> {
    vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![Case::new(Vec::new(), vec![Write::Turn(DIRECTION, 1)])],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cog_shows_at_one_direction_only() {
        let shown: Vec<u16> = (0..4).filter(|&d| cog_shown(&[d]) == 1).collect();
        assert_eq!(shown, vec![COG_DIRECTION]);
    }

    #[test]
    fn the_speed_lever_turns_the_fortress_one_direction() {
        let buttons = speed_lever_buttons();
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0].cases[0].writes, vec![Write::Turn(DIRECTION, 1)]);
    }
}
