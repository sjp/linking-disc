//! Compiles the IR into DVD navigation.
//!
//! [`layout`] chooses, for each scene, the button selected on entry and where each arrow
//! key moves from each button, so that every button can be reached from every other.
//! [`AdjacencyOverrides`] adjusts the result by hand, scene by scene.
//!
//! [`compile`] turns a whole disc into a [`CompiledDisc`]: one still menu per scene,
//! spread over the menu domains of as few titlesets as [`Limits`] allow, with button
//! rectangles in the output frame, arrow-key links, and the command of every button.
//! It is the input of every authoring backend.
//!
//! [`allocate`] packs the disc's state variables into the general parameter registers
//! left by the program's own ([`ProgramRegister`]) and the backend's
//! ([`Limits::reserved_gprms`]), and gives each a [`Field`] whose helpers read and
//! write it with register arithmetic ([`Set`]).
//!
//! [`nav`] is the DVD VM's instruction set, [`NavCommand`], and its 8-byte encoding,
//! shared by every backend that writes navigation commands and every tool that reads
//! them back.

mod adjacency;
mod code;
mod limits;
pub mod lower;
pub mod nav;
mod program;
mod registers;
pub mod remote;
mod scene;

pub use adjacency::{
    Adjacency, AdjacencyOverrides, Direction, LayoutError, Links, SceneOverrides, layout,
    layout_disc, layout_with,
};
pub use limits::{Authoring, Limits};
pub use nav::NavCommand;
pub use program::{
    Command, CompileError, CompiledDisc, Menu, MenuButton, MenuRef, Pgc, RemoteKeys, Test,
    Titleset, compile,
};
pub use registers::{
    Allocation, Field, GPRMS, Gprms, Operand, ProgramRegister, Set, SetOp, allocate,
};
pub use remote::ScreenStill;
