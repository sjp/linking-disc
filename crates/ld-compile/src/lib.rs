//! Compiles the IR into DVD navigation.
//!
//! [`layout`] chooses, for each scene, the button selected on entry and where each arrow
//! key moves from each button, so that every button can be reached from every other.
//! [`AdjacencyOverrides`] adjusts the result by hand, scene by scene.

mod adjacency;

pub use adjacency::{
    Adjacency, AdjacencyOverrides, Direction, LayoutError, Links, SceneOverrides, layout,
    layout_disc, layout_with,
};
