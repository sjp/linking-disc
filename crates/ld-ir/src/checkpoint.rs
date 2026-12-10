//! Checkpoints: what a save code keeps, and where loading one puts play.
//!
//! A code keeps the [`Life::Progress`](crate::Life::Progress) variables and one of the
//! checkpoint scenes. Loading a code:
//!
//! 1. gives every variable its initial value, except the progress variables, which
//!    take the code's values in the bits it keeps ([`Kept`]) and 0 in the others;
//! 2. applies each [`Restore`] in order, when its condition holds, to give back the
//!    bits the code does not keep from those it does, and the game-long state they
//!    stand for (a machine put in a state that gives the progress kept, say);
//! 3. enters the checkpoint's scene, as a button's `go_to` does: its local variables
//!    reset and its `on_enter` effects applied.
//!
//! A code can therefore stand only for a progress state that step 2 gives back whole:
//! the bits it does not keep must be the ones its restore rules give.
//!
//! A code shown in the middle of play names the checkpoint of the scene play is in
//! ([`Checkpoints::named_in`]): the checkpoint of the [`Region`] that lists the scene,
//! such as the arrival point of the age it belongs to.

use serde::{Deserialize, Serialize};

use crate::{Condition, Effect, SceneId, VariableId};

/// What a save code keeps and where loading one puts play.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoints {
    /// The scenes a code can put play in, in the order a code numbers them: at least
    /// one, each once.
    pub scenes: Vec<SceneId>,
    /// The progress variables a code keeps only some bits of, each once. A progress
    /// variable not listed is kept whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Kept>,
    /// The rules that give back, on loading a code, the bits it does not keep and the
    /// game-long state the code stands for, applied in order. They change no variable
    /// local to scenes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restore: Vec<Restore>,
    /// The parts of the game whose scenes a code shown there names by one checkpoint,
    /// each scene in at most one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Region>,
}

impl Checkpoints {
    /// The checkpoint a code shown in `scene` names: the checkpoint of the region that
    /// lists the scene, or else the scene itself if it is a checkpoint, or else the
    /// first checkpoint.
    pub fn named_in(&self, scene: SceneId) -> SceneId {
        if let Some(region) = self.regions.iter().find(|r| r.scenes.contains(&scene)) {
            return region.checkpoint;
        }
        if self.scenes.contains(&scene) {
            return scene;
        }
        self.scenes[0]
    }
}

/// A part of the game, such as an age, and the checkpoint a code shown in any of its
/// scenes names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    /// The checkpoint, one of [`Checkpoints::scenes`].
    pub checkpoint: SceneId,
    /// The scenes.
    pub scenes: Vec<SceneId>,
}

/// The bits of a progress variable that a code keeps: `width` bits from bit `low` (bit 0
/// the least significant), within the bits the variable's range needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    /// The variable.
    pub variable: VariableId,
    /// The lowest bit kept.
    pub low: u8,
    /// The number of bits kept, at least one.
    pub width: u8,
}

/// An effect that loading a code applies when its condition holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restore {
    /// When the effect applies, read after the code's values and the rules before.
    pub when: Condition,
    /// The effect, on a progress or game-long variable.
    pub effect: Effect,
}

/// The bits a variable of `values` values needs: at least one.
pub fn bits_for(values: u16) -> u8 {
    let largest = values.saturating_sub(1);
    (16 - largest.leading_zeros() as u8).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_names_its_region_s_checkpoint() {
        let checkpoints = Checkpoints {
            scenes: vec![SceneId(10), SceneId(30)],
            kept: Vec::new(),
            restore: Vec::new(),
            regions: vec![Region {
                checkpoint: SceneId(30),
                scenes: vec![SceneId(10), SceneId(40)],
            }],
        };
        let named: Vec<u32> = [10, 20, 30, 40]
            .map(|s| checkpoints.named_in(SceneId(s)).0)
            .to_vec();
        assert_eq!(named, [30, 10, 30, 30]);
    }

    #[test]
    fn bits_follow_ranges() {
        let bits: Vec<u8> = [1, 2, 3, 4, 5, 14, 128, 129, u16::MAX]
            .map(bits_for)
            .to_vec();
        assert_eq!(bits, [1, 1, 2, 2, 3, 4, 7, 8, 16]);
    }
}
