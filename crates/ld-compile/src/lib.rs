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
//! [`savecode`] turns a checkpoint into a save code and a code back into a checkpoint,
//! by the layout the disc's [`Checkpoints`](ld_ir::Checkpoints) give.
//!
//! [`nav`] is the DVD VM's instruction set, [`NavCommand`], and its 8-byte encoding,
//! shared by every backend that writes navigation commands and every tool that reads
//! them back.

mod adjacency;
mod code;
pub mod enter_code;
mod limits;
pub mod lower;
pub mod nav;
pub mod pages;
mod program;
mod registers;
pub mod remote;
pub mod savecode;
mod scene;
pub mod show_code;

pub use adjacency::{
    Adjacency, AdjacencyOverrides, Direction, LayoutError, Links, SceneOverrides, layout,
    layout_disc, layout_with,
};
pub use limits::{
    Authoring, CLIP_BYTES_PER_MILLI, ClipVob, Limits, MENU_VOB_BYTES, SKIP_AFTER_MILLIS, SPILL,
    STILL_MENU_BYTES, clip_bytes, clip_vob, dvdauthor_pre, menu_bytes, scene_bytes,
};
pub use nav::NavCommand;
pub use program::{
    Command, CompileError, CompiledDisc, KeptLooks, Menu, MenuButton, MenuRef, Pgc, RemoteKeys,
    ShownLook, Test, Titleset, compile, compile_keeping,
};
pub use registers::{
    Allocation, Field, GPRMS, Gprms, Operand, ProgramRegister, Set, SetOp, allocate,
};
pub use remote::ScreenStill;
pub use scene::SKIP;
