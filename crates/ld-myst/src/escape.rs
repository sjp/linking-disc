//! Mechanical's escape from the elevator at the top of the fortress, as the disc carries
//! it. In the game the elevator's middle button, pressed at the top, starts a countdown
//! of a few seconds, after which the elevator goes down to the middle of the shaft: a
//! player still in it rides down with it, and one who steps out in time is left at the
//! top with the elevator gone, which opens the way to the fortress's rotation room. On
//! the disc there is no timer: once the middle button is pressed, the player chooses
//! between pressing it again, which stays in the elevator for the ride down, and the
//! doorway, which steps out (the doorway's own script, the wait for the countdown
//! being nothing). `docs/puzzles.md` (Mechanical: the elevator escape) describes the
//! design.

use std::collections::BTreeSet;

use crate::actions::{Band, Case, ControlButton, Write};

/// The elevator's floor: 0 at the bottom, 1 in the middle of the shaft, 2 at the top.
const FLOOR: u16 = 13;
const MIDDLE: u16 = 1;
/// The countdown at the top: 0 not started, 1 counting, 2 run out ("too late").
const COUNTDOWN: u16 = 14;
const COUNTING: u16 = 1;
const RUN_OUT: u16 = 2;
/// The player in the elevator's car, which the countdown's start sets and stepping
/// out flips back.
const IN_CAR: u16 = 23;

/// The top of the shaft, its middle button, and the car in the middle of the shaft,
/// where a player who stays rides down to.
const TOP: u16 = 6120;
const MIDDLE_BUTTON: u16 = 2;
const MIDDLE_CAR: u16 = 6327;

/// The wait for the countdown to run out, which stepping out calls before the elevator
/// leaves. (The countdown's start, 122, is called only by the middle button, which the
/// escape's button replaces.)
pub(crate) const WAIT: u16 = 126;
/// The rotation room's call button's handler, which only stops the gears' movie.
pub(crate) const STOP_GEARS: u16 = 124;

/// The buttons that the escape gives a hotspot in place of its script, by card and
/// hotspot; `None` for any other.
pub(crate) fn buttons(card: u16, index: u16) -> Option<Vec<ControlButton>> {
    ((card, index) == (TOP, MIDDLE_BUTTON)).then(middle_button)
}

/// The middle button at the top: with the countdown not started, it starts it with the
/// player in the car, as the game's button does; while it counts, it stays in the car
/// until the countdown runs out and the elevator rides down to the middle, with the
/// countdown left run out, as the game does when the player waits. (The top never
/// shows the countdown run out, as its entry sets it back to not started; the button
/// rides down there too, so that the top always has a way on.)
fn middle_button() -> Vec<ControlButton> {
    vec![ControlButton {
        band: Band::WHOLE,
        cases: vec![
            Case::new(
                vec![(COUNTDOWN, BTreeSet::from([0]))],
                vec![Write::Set(COUNTDOWN, COUNTING), Write::Set(IN_CAR, 1)],
            ),
            Case {
                when: vec![(COUNTDOWN, BTreeSet::from([COUNTING, RUN_OUT]))],
                writes: vec![Write::Set(FLOOR, MIDDLE), Write::Set(COUNTDOWN, RUN_OUT)],
                to: Some(MIDDLE_CAR),
            },
        ],
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_middle_button_at_the_top_is_redesigned() {
        assert!(buttons(TOP, MIDDLE_BUTTON).is_some());
        assert!(buttons(TOP, 0).is_none());
        assert!(buttons(MIDDLE_CAR, MIDDLE_BUTTON).is_none());
    }

    #[test]
    fn the_middle_button_starts_the_countdown_then_rides_down() {
        let cases = &buttons(TOP, MIDDLE_BUTTON).unwrap()[0].cases;
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].to, None);
        assert!(cases[0].writes.contains(&Write::Set(COUNTDOWN, COUNTING)));
        assert_eq!(cases[1].to, Some(MIDDLE_CAR));
        assert!(cases[1].writes.contains(&Write::Set(FLOOR, MIDDLE)));
    }
}
