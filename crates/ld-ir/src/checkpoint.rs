//! Checkpoints: what a save code keeps, and where loading one puts play.
//!
//! A code keeps the [`Life::Progress`](crate::Life::Progress) variables and one of the
//! checkpoint scenes. Loading a code:
//!
//! 1. gives every variable its initial value, except the progress variables, which
//!    take the code's values in the bits it keeps ([`Kept`]) and 0 in the others;
//! 2. applies each [`Restore`] in order, when its condition holds, to give back the
//!    bits the code does not keep from those it does;
//! 3. enters the checkpoint's scene, as a button's `go_to` does: its local variables
//!    reset and its `on_enter` effects applied.
//!
//! A code can therefore stand only for a progress state that step 2 gives back whole:
//! the bits it does not keep must be the ones its restore rules give.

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
    /// The rules that give back, on loading a code, the bits it does not keep, applied
    /// in order. They change only progress variables.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub restore: Vec<Restore>,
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
    /// The effect, on a progress variable.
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
    fn bits_follow_ranges() {
        let bits: Vec<u8> = [1, 2, 3, 4, 5, 14, 128, 129, u16::MAX]
            .map(bits_for)
            .to_vec();
        assert_eq!(bits, [1, 1, 2, 2, 3, 4, 7, 8, 16]);
    }
}
