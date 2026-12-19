//! The Myst game model, above the DVD-agnostic IR.
//!
//! A [`Stack`] is one age's archive read into cards: each card's `VIEW`, its hotspots
//! with their cursors and decoded actions, and its `INIT` and `EXIT` scripts.
//! [`NavGraph`] is the stack's navigation graph: which card each hotspot leads to with
//! every variable at 0, the class of each hotspot, and the cards reachable from the
//! start card ([`start_card`]). [`NavGraph::to_json`] and [`NavGraph::to_dot`] write it
//! out for checking by eye. [`lower_stack`] lowers the cards reachable from the start
//! card to an IR [`Disc`](ld_ir::Disc) of stills and buttons, with a [`Report`] of what
//! it left out. [`lower_stack_with_state`] lowers it with the game's state instead: a
//! still for each look a card's state can give it, composited from the card's image
//! lists where needed ([`Still`]), and buttons shown only in the states where their
//! hotspot leads somewhere. [`VariableIndex`] lists every place the stack's data names a game
//! variable, and whether it reads or writes it. [`HandlerIndex`] lists every place it calls
//! one of the engine's age handlers. [`catalogue`] gives, for every variable of every age
//! and the state the engine keeps itself, its range, initial value and how long it lives.
//! [`Variants`] counts the distinct stills and menus each card needs for the state it
//! can be in, and [`Checkpoints`] the progress states a save code has to tell apart.
//! A disc lowered with state names the pages the player can carry and the books they
//! go in, for the pages screens ([`Pages`](ld_ir::Pages)).

mod actions;
mod age_pages;
mod atrus;
mod background;
mod book;
mod catalogue;
mod checkpoints;
mod click_sounds;
mod clips;
mod clock;
mod code_lock;
mod copies;
mod courtyard;
mod drawers;
mod elevator;
mod error;
mod escape;
mod fireplace;
mod fortress;
mod gears;
mod generator;
mod handlers;
mod imager;
mod links;
mod loops;
mod lower;
mod lower_state;
mod maze;
mod movies;
mod music;
mod nav;
mod observatory;
mod one_shots;
mod output;
mod pages;
mod power;
mod pump;
mod receiver;
mod rocket;
mod safe;
mod sound_lock;
mod stack;
mod state;
mod story;
mod tower;
mod tree;
mod variables;
mod variants;
mod water;

pub use actions::end_screens;
pub use background::{FADE_IN_MILLIS, HELD_MILLIS, SoundSource};
pub use catalogue::{Bits, GLOBAL, Kind, Life, SYNTHETIC, Variable, catalogue, lookup};
pub use checkpoints::{ARRIVAL_CARDS, Checkpoints};
pub use clips::{
    CARD_SIZE, CLIP_MOVIES, CUE_FADE_MILLIS, ClipBackdrop, ClipLayer, ClipMovie, ClipPart,
    ClipPlace, ClipSound, ClipSource, ClipSpan, FLY_BYS, OPENING, OpeningPlace, wave_millis,
};
pub use copies::original_scene;
pub use error::Error;
pub use handlers::{Call, CallPlace, ControlRole, HandlerIndex, HoverRole};
pub use links::{Age, Game, LINKS, lower_game, lower_game_with_movies};
pub use lower::{
    ImageRef, Lowering, MAX_BUTTONS, Report, Still, StillLayer, StillLine, StillMovie, lower_stack,
};
pub use lower_state::{BUTTON_ID_STEP, MAX_STATES, StateReport, lower_stack_with_state};
pub use movies::{MOVIE_POSITIONS, MoviePlace, MoviePosition, movie_name};
pub use music::CUE_MILLIS;
pub use nav::{Edge, HotspotClass, NavGraph, NavHotspot, start_card};
pub use stack::{Card, Hotspot, Stack};
pub use variables::{Access, Place, ScriptPlace, Summary, Use, VariableIndex};
pub use variants::{CardVariants, Variants};
