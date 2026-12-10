//! Channelwood's water as the disc carries it. In the game a tank valve lets water out of
//! the windmill's tank into a tree of pipes, and six pipe valves each send it one way
//! or the other at a fork; where it ends up decides which of the pump bridge and the
//! three elevators can be worked, and which pipes are heard. The engine keeps the seven
//! valves as bits of one value and computes about twenty variables from them when they
//! are read. On the disc each valve is a stored variable of two values that a button
//! flips, and those variables are computed from them where they are read, so they take
//! no bits of their own. The pipes are here as plain facts. `docs/puzzles.md`
//! (Channelwood: the water) describes the design.

use crate::actions::{Band, Case, ControlButton, Write};

/// The tank valve: 1 open.
pub(crate) const TANK: u16 = 8;
/// The pipe valves, each 0 or 1 by the side it sends the water to.
pub(crate) const PIPE_VALVES: [u16; 6] = [9, 10, 11, 12, 13, 14];
/// The tank valve and the pipe valves, in the order the formulas read them.
pub(crate) const VALVES: [u16; 7] = [TANK, 9, 10, 11, 12, 13, 14];
/// The pipe bridge extended, which carries the water on to the book room's elevator.
pub(crate) const PIPE_BRIDGE: u16 = 6;
/// The valves and the pipe bridge, in the order the formulas that also read it read
/// them.
pub(crate) const VALVES_AND_BRIDGE: [u16; 8] = [TANK, 9, 10, 11, 12, 13, 14, PIPE_BRIDGE];

/// Where the water goes from a valve on one of its sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// On to another valve.
    Valve(u16),
    /// Out at the end of a pipe.
    End,
}

/// The pipes: for each valve, where its side 0 and its side 1 lead. The tank's side 0
/// is shut. The ends are, from the first pipe valve on: its side 1 the second
/// elevator; the fourth's sides the pipe bridge (and over it the book room's elevator)
/// and the first elevator; the fifth's side 0 and the sixth's side 1 the fork to the
/// pump; the fifth's side 1 the pipe down a tree, the sixth's side 0 the water.
const PIPES: [(u16, [Next; 2]); 7] = [
    (TANK, [Next::End, Next::Valve(9)]),
    (9, [Next::Valve(10), Next::End]),
    (10, [Next::Valve(14), Next::Valve(11)]),
    (11, [Next::Valve(13), Next::Valve(12)]),
    (12, [Next::End, Next::End]),
    (13, [Next::End, Next::End]),
    (14, [Next::End, Next::End]),
];

/// A pipe, by the valve it leaves and the side.
type Pipe = (u16, u16);

/// The pipes that lead to what the water works: the second elevator, the first, the
/// pipe bridge (on to the book room's elevator), and the two ways into the pump's fork.
const SECOND_ELEVATOR: Pipe = (9, 1);
const FIRST_ELEVATOR: Pipe = (12, 1);
const TO_PIPE_BRIDGE: Pipe = (12, 0);
const FORK_FROM_RIGHT: Pipe = (13, 0);
const FORK_FROM_LEFT: Pipe = (14, 1);

/// The pipe each water sound of the catalogue is heard in, 19 to 29: the tank's
/// outlet, then the pipes that leave the valves.
const SOUNDS: [(u16, Pipe); 11] = [
    (19, (TANK, 1)),
    (20, (9, 0)),
    (21, (10, 1)),
    (22, (11, 1)),
    (23, (11, 0)),
    (24, (10, 0)),
    (25, TO_PIPE_BRIDGE),
    (26, (13, 1)),
    (27, FORK_FROM_RIGHT),
    (28, FORK_FROM_LEFT),
    (29, (14, 0)),
];

/// Whether water runs in `pipe` with the valves at `valves` (in the order of
/// [`VALVES`]): it runs from the tank through each valve to the side the valve is at.
fn runs(valves: &[u16], pipe: Pipe) -> bool {
    let at = |valve: u16| {
        let place = VALVES.iter().position(|&v| v == valve).expect("a valve");
        valves[place].min(1)
    };
    let mut valve = TANK;
    loop {
        let side = at(valve);
        if valve == pipe.0 {
            return side == pipe.1;
        }
        let (_, next) = PIPES.iter().find(|(v, _)| *v == valve).expect("a valve");
        match next[usize::from(side)] {
            Next::Valve(v) => valve = v,
            Next::End => return false,
        }
    }
}

/// A computed variable's value from the values of the variables it is computed from.
type Eval = fn(&[u16]) -> u16;

/// The computed variables of the catalogue that the valves decide: each with the
/// variables it is computed from (the valves, and for some the pipe bridge) and how.
pub(crate) const FORMULAS: [(u16, &[u16], Eval); 17] = [
    (3, &VALVES, |s| value(3, s)),
    (4, &VALVES_AND_BRIDGE, |s| value(4, s)),
    (7, &VALVES, |s| value(7, s)),
    (15, &VALVES, |s| value(15, s)),
    (19, &VALVES, |s| value(19, s)),
    (20, &VALVES, |s| value(20, s)),
    (21, &VALVES, |s| value(21, s)),
    (22, &VALVES, |s| value(22, s)),
    (23, &VALVES, |s| value(23, s)),
    (24, &VALVES, |s| value(24, s)),
    (25, &VALVES, |s| value(25, s)),
    (26, &VALVES, |s| value(26, s)),
    (27, &VALVES, |s| value(27, s)),
    (28, &VALVES, |s| value(28, s)),
    (29, &VALVES, |s| value(29, s)),
    (31, &VALVES, |s| value(31, s)),
    (32, &VALVES_AND_BRIDGE, |s| value(32, s)),
];

/// The value of a computed variable that the valves decide, with the variables it is
/// computed from at `values` (the valves in the order of [`VALVES`], then the pipe
/// bridge): 0 for any other number.
fn value(number: u16, values: &[u16]) -> u16 {
    let bridge = || values.get(7).copied().unwrap_or(0) != 0;
    let runs = |pipe| runs(values, pipe);
    match number {
        3 => u16::from(runs(SECOND_ELEVATOR)),
        15 => u16::from(runs(FIRST_ELEVATOR)),
        4 => u16::from(runs(TO_PIPE_BRIDGE) && bridge()),
        7 => u16::from(runs(FORK_FROM_RIGHT) || runs(FORK_FROM_LEFT)),
        // The pump's fork: 2 with water from the left, 1 from the right, else 0.
        31 if runs(FORK_FROM_LEFT) => 2,
        31 => u16::from(runs(FORK_FROM_RIGHT)),
        // The pipe to the book room: 0 dry, 1 with water stopped at the pipe bridge, 2
        // running over it.
        32 if runs(TO_PIPE_BRIDGE) => 1 + u16::from(bridge()),
        32 => 0,
        n => SOUNDS
            .iter()
            .find(|(s, _)| *s == n)
            .map_or(0, |&(_, pipe)| u16::from(runs(pipe))),
    }
}

/// The tank valve's handlers: open it, and shut it.
pub(crate) const TANK_OPEN: u16 = 104;
pub(crate) const TANK_SHUT: u16 = 122;

/// Opening or shutting the tank valve.
pub(crate) fn tank_cases(open: bool) -> Vec<Case> {
    vec![Case::new(
        Vec::new(),
        vec![Write::Set(TANK, u16::from(open))],
    )]
}

/// A pipe valve's handle, from each of its three views, by its mouse-down, drag and
/// mouse-up handlers.
pub(crate) const VALVE_HANDLES: [[u16; 3]; 3] = [[111, 110, 112], [114, 113, 112], [116, 115, 112]];
/// The `INIT` handler of a valve's card that names the valve its handle sets, by its
/// variable word.
pub(crate) const VALVE_INIT: u16 = 202;

/// A pipe valve's handle, for the valve `valve`: one button that turns it to its other
/// side.
pub(crate) fn valve_buttons(valve: u16) -> Option<Vec<ControlButton>> {
    PIPE_VALVES.contains(&valve).then(|| {
        vec![ControlButton {
            band: Band::WHOLE,
            cases: vec![Case::new(Vec::new(), vec![Write::Toggle(valve)])],
        }]
    })
}

/// A lever's drag handler that, pulled all the way, runs the script of the hotspot
/// its card's `INIT` handler [`LEVER_INIT`] names: the pump bridge, the elevators and
/// the stair door.
pub(crate) const LEVER_DRAG: u16 = 108;
pub(crate) const LEVER_INIT: u16 = 201;
/// The drag handlers of levers that do nothing but make a sound: those that do not
/// work from their side, and the one on card 3271.
pub(crate) const DEAD_LEVER_DRAGS: [u16; 2] = [107, 125];

/// The handler of the hotspot that steps into an elevator once its door is open: its
/// second argument is the card.
pub(crate) const STEP_IN: u16 = 102;

/// Stepping into an elevator: to the handler's card.
pub(crate) fn step_in_cases(args: &[u16]) -> Option<Vec<Case>> {
    Some(vec![Case {
        when: Vec::new(),
        writes: Vec::new(),
        to: Some(*args.get(1)?),
    }])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of the valves with the tank open and each pipe valve at the bit of
    /// `bits` of its place, the first pipe valve the highest.
    fn open(bits: u16) -> Vec<u16> {
        let mut values = vec![1];
        values.extend((0..6).rev().map(|place| (bits >> place) & 1));
        values
    }

    #[test]
    fn with_the_tank_shut_no_pipe_runs() {
        for bits in 0..64 {
            let mut values = open(bits);
            values[0] = 0;
            values.push(1);
            for n in [
                3, 4, 7, 15, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 31, 32,
            ] {
                assert_eq!(value(n, &values), 0, "{n} with {bits:06b}");
            }
        }
    }

    #[test]
    fn each_valve_setting_sends_the_water_to_one_end() {
        // Each of the 64 settings works exactly one of the elevators, the pump or the
        // ends that work nothing, and the book room's only over the pipe bridge.
        for bits in 0..64 {
            let mut values = open(bits);
            values.push(1);
            let worked: u16 = [3, 4, 7, 15].iter().map(|&n| value(n, &values)).sum();
            let idle = u16::from(runs(&values, (13, 1)) || runs(&values, (14, 0)));
            assert_eq!(worked + idle, 1, "{bits:06b}");
            values[7] = 0;
            assert_eq!(value(4, &values), 0);
        }
    }

    #[test]
    fn the_fork_and_the_book_room_pipe_say_where_the_water_comes_from() {
        // From the left: the first pipe valve to 0, the second to 0, the sixth to 1.
        let from_left = open(0b000001);
        assert_eq!((value(31, &from_left), value(7, &from_left)), (2, 1));
        // From the right: the second valve to 1, the third and the fifth to 0.
        let from_right = open(0b010000);
        assert_eq!((value(31, &from_right), value(7, &from_right)), (1, 1));
        // To the pipe bridge: the second and third to 1, the fourth to 0.
        let mut bridge = open(0b011000);
        bridge.push(0);
        assert_eq!((value(32, &bridge), value(4, &bridge)), (1, 0));
        bridge[7] = 1;
        assert_eq!((value(32, &bridge), value(4, &bridge)), (2, 1));
    }

    #[test]
    fn a_valve_button_flips_its_valve() {
        let buttons = valve_buttons(11).unwrap();
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0].cases[0].writes, vec![Write::Toggle(11)]);
        assert!(valve_buttons(8).is_none());
    }
}
