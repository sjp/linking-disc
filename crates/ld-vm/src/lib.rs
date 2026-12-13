//! Simulates a DVD player on the backend-neutral menu program of a compiled disc.
//!
//! [`Vm`] runs the program one remote key press at a time: it knows which menu is
//! shown, which button is selected and what the general parameter registers hold, and
//! what each [`Key`] does from there, register arithmetic and compare-and-skip blocks
//! included. [`Vm::run`] replays a script of key presses and returns the [`Trace`].
//!
//! [`check`] explores every state the keys can reach from first play, breadth first,
//! and reports as [`Finding`]s every menu that cannot be shown, every button the arrow
//! keys cannot select, every command or link that leads nowhere, every menu with no
//! way out, and every read of a register the program never wrote or arithmetic that
//! leaves a register's range. Its [`Report`] also gives the shortest key sequence to
//! each menu, for trying the disc on a real player.

mod check;
mod machine;
mod prune;
mod run;

pub use check::{
    Area, Component, DEFAULT_MAX_STATES, Finding, FindingKind, Link, Look, MenuPath, Options,
    ParseFindingKindError, Region, Report, check, check_confirming,
};
pub use machine::{Bits, Fault, Key, Origin, ParseKeyError, Registers, State, Vm};
pub use prune::{
    MOST_JOINT_VALUES, Pruned, checkpoint_codes, compile_pruned, component_options,
    exploration_options,
};
pub use run::{RunError, Step, Trace, parse_keys};
