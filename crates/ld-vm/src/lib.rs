//! Simulates a DVD player on the backend-neutral menu program of a compiled disc.
//!
//! [`Vm`] runs the program one remote key press at a time: it knows which menu is
//! shown and which button is selected, and what each [`Key`] does from there.
//!
//! [`check`] explores every state the keys can reach from first play, breadth first,
//! and reports as [`Finding`]s every menu that cannot be shown, every button the arrow
//! keys cannot select, every command or link that leads nowhere, and every menu with no
//! way out. Its [`Report`] also gives the shortest key sequence to each menu, for
//! trying the disc on a real player.

mod check;
mod machine;

pub use check::{
    Finding, FindingKind, Link, MenuPath, Options, Origin, ParseFindingKindError, Report, check,
};
pub use machine::{Fault, Key, State, Vm};
