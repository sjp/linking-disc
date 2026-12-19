//! Game state in the IR: variables, the conditions that read them and the effects that
//! write them.
//!
//! A variable holds one of `values` small whole numbers, 0 to `values - 1`, and starts
//! at its initial value. Conditions compare variables with constants and combine the
//! comparisons; effects set, flip or step a variable within its range. Everything here
//! is something a DVD player can do with its registers' compare and arithmetic
//! instructions, so no condition or effect ever needs a loop or a second variable on
//! the right-hand side.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::SceneId;

/// The ID of a variable. IDs are chosen by the lowering stage, are stable from one run
/// to the next, and order variables deterministically.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VariableId(pub u32);

impl fmt::Display for VariableId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "variable {}", self.0)
    }
}

/// A piece of game state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    /// The variable's ID.
    pub id: VariableId,
    /// The number of values it can hold: 0 to `values - 1`.
    pub values: u16,
    /// The value it holds when play starts, and whenever its [`Life`] resets it.
    pub initial: u16,
    /// How long its value is kept.
    pub life: Life,
}

/// How long a variable keeps its value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Life {
    /// Kept for the whole game, and recorded in a save code.
    Progress,
    /// Kept for the whole game, but not recorded in a save code: loading a code sets it
    /// back to its initial value.
    Game,
    /// Meaningful only while play is in one of these scenes: it takes its initial value
    /// whenever play goes to one of them from a scene not in the list. Variables whose
    /// lists share no scene never hold a value at the same time.
    Local(Vec<SceneId>),
}

/// How a variable is compared with a constant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comparison {
    /// Equal to.
    Eq,
    /// Not equal to.
    Ne,
    /// Less than.
    Lt,
    /// Less than or equal to.
    Le,
    /// Greater than.
    Gt,
    /// Greater than or equal to.
    Ge,
}

impl Comparison {
    /// Whether `left` compares with `right` this way.
    pub fn holds(self, left: u16, right: u16) -> bool {
        match self {
            Comparison::Eq => left == right,
            Comparison::Ne => left != right,
            Comparison::Lt => left < right,
            Comparison::Le => left <= right,
            Comparison::Gt => left > right,
            Comparison::Ge => left >= right,
        }
    }
}

/// A test of the game state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// A variable compared with a constant.
    Compare {
        /// The variable.
        variable: VariableId,
        /// How it is compared.
        op: Comparison,
        /// The constant, within the variable's range.
        value: u16,
    },
    /// At least one of the bits of `mask` is set in the variable's value, for a
    /// variable that holds a set of flags as bits.
    AnyBits {
        /// The variable.
        variable: VariableId,
        /// The bits tested: not zero, and no bit above those the range needs.
        mask: u16,
    },
    /// Every one of the conditions holds. The list is not empty.
    And(Vec<Condition>),
    /// At least one of the conditions holds. The list is not empty.
    Or(Vec<Condition>),
    /// The condition does not hold.
    Not(Box<Condition>),
}

impl Condition {
    /// The condition "`variable` equals `value`".
    pub fn equals(variable: VariableId, value: u16) -> Self {
        Condition::Compare {
            variable,
            op: Comparison::Eq,
            value,
        }
    }

    /// Whether the condition holds when each variable has the value `value` gives it.
    pub fn holds(&self, value: &impl Fn(VariableId) -> u16) -> bool {
        match self {
            Condition::Compare {
                variable,
                op,
                value: constant,
            } => op.holds(value(*variable), *constant),
            Condition::AnyBits { variable, mask } => value(*variable) & mask != 0,
            Condition::And(all) => all.iter().all(|c| c.holds(value)),
            Condition::Or(any) => any.iter().any(|c| c.holds(value)),
            Condition::Not(c) => !c.holds(value),
        }
    }

    /// Adds every variable the condition reads to `into`.
    pub fn variables(&self, into: &mut BTreeSet<VariableId>) {
        match self {
            Condition::Compare { variable, .. } | Condition::AnyBits { variable, .. } => {
                into.insert(*variable);
            }
            Condition::And(list) | Condition::Or(list) => {
                for c in list {
                    c.variables(into);
                }
            }
            Condition::Not(c) => c.variables(into),
        }
    }
}

/// What happens when a step takes a variable past either end of its range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AtEnd {
    /// Go round to the other end: the step is taken modulo the number of values.
    Wrap,
    /// Stop at the end.
    Clamp,
}

/// A change to one variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Effect {
    /// Set the variable to a constant within its range.
    Set {
        /// The variable.
        variable: VariableId,
        /// The value.
        value: u16,
    },
    /// Flip a variable of two values between 0 and 1.
    Toggle {
        /// The variable.
        variable: VariableId,
    },
    /// Flip the bits of `mask` in the value of a variable that holds a set of flags as
    /// bits, whose number of values is a power of two.
    FlipBits {
        /// The variable.
        variable: VariableId,
        /// The bits flipped: not zero, and below the number of values.
        mask: u16,
    },
    /// Add a constant, from 1 to one less than the number of values.
    Add {
        /// The variable.
        variable: VariableId,
        /// The amount.
        amount: u16,
        /// What happens past the top of the range.
        at_end: AtEnd,
    },
    /// Subtract a constant, from 1 to one less than the number of values.
    Subtract {
        /// The variable.
        variable: VariableId,
        /// The amount.
        amount: u16,
        /// What happens past the bottom of the range.
        at_end: AtEnd,
    },
}

impl Effect {
    /// The variable the effect changes.
    pub fn variable(&self) -> VariableId {
        match *self {
            Effect::Set { variable, .. }
            | Effect::Toggle { variable }
            | Effect::FlipBits { variable, .. }
            | Effect::Add { variable, .. }
            | Effect::Subtract { variable, .. } => variable,
        }
    }

    /// The value the effect leaves in a variable of `values` values that held
    /// `current`. The effect must be valid for the variable.
    pub fn apply(&self, current: u16, values: u16) -> u16 {
        let (current, values) = (u32::from(current), u32::from(values));
        let next = match *self {
            Effect::Set { value, .. } => u32::from(value),
            Effect::Toggle { .. } => current ^ 1,
            Effect::FlipBits { mask, .. } => current ^ u32::from(mask),
            Effect::Add { amount, at_end, .. } => {
                let sum = current + u32::from(amount);
                match at_end {
                    AtEnd::Wrap => sum % values,
                    AtEnd::Clamp => sum.min(values - 1),
                }
            }
            Effect::Subtract { amount, at_end, .. } => {
                let amount = u32::from(amount);
                match at_end {
                    AtEnd::Wrap => (current + values - amount % values) % values,
                    AtEnd::Clamp => current.saturating_sub(amount),
                }
            }
        };
        u16::try_from(next).expect("a value within a u16 range")
    }
}

/// One of a scene's stills, shown when its condition holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    /// When the still is shown.
    pub when: Condition,
    /// The still.
    pub still: crate::MediaRef,
    /// A clip played over and over in place of the still, with the scene's buttons
    /// live; none for a still look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<crate::Clip>,
    /// What showing the still on entering the scene does to the music playing; nothing
    /// if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<Cue>,
    /// The sound held under the still; none for a silent look, and always none for a
    /// look in motion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<crate::HeldSound>,
}

/// What showing a look on entering its scene does to the music playing: the music a
/// game variable holds, by a value of its own (0 for none). Where the variable holds
/// another value, showing the look sets it to `music` and plays `clip`, the start of
/// that music over the look, once, with the scene's buttons live, then shows the look;
/// where it holds `music` already, the music plays on and the look is shown at once.
/// Moving to a look that stops the music, or plays another sound in its place, is a cue
/// of 0 and no clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    /// The variable that holds the music playing.
    pub variable: VariableId,
    /// The music the look starts, or 0 for none.
    pub music: u16,
    /// The start of the music over the look, played as the music starts; none for none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<crate::Clip>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const V: VariableId = VariableId(0);

    fn step(add: bool, amount: u16, at_end: AtEnd) -> Effect {
        if add {
            Effect::Add {
                variable: V,
                amount,
                at_end,
            }
        } else {
            Effect::Subtract {
                variable: V,
                amount,
                at_end,
            }
        }
    }

    #[test]
    fn effects_stay_in_range() {
        assert_eq!(
            Effect::Set {
                variable: V,
                value: 3
            }
            .apply(7, 10),
            3
        );
        assert_eq!(Effect::Toggle { variable: V }.apply(0, 2), 1);
        assert_eq!(Effect::Toggle { variable: V }.apply(1, 2), 0);
        let flip = Effect::FlipBits {
            variable: V,
            mask: 0b1010,
        };
        assert_eq!(flip.apply(0b0110, 16), 0b1100);
        assert_eq!(flip.apply(0b1100, 16), 0b0110);
        assert_eq!(step(true, 1, AtEnd::Wrap).apply(9, 10), 0);
        assert_eq!(step(true, 3, AtEnd::Wrap).apply(8, 10), 1);
        assert_eq!(step(true, 3, AtEnd::Clamp).apply(8, 10), 9);
        assert_eq!(step(false, 1, AtEnd::Wrap).apply(0, 10), 9);
        assert_eq!(step(false, 3, AtEnd::Wrap).apply(1, 10), 8);
        assert_eq!(step(false, 3, AtEnd::Clamp).apply(1, 10), 0);
        assert_eq!(step(true, 1, AtEnd::Wrap).apply(u16::MAX - 1, u16::MAX), 0);
    }

    #[test]
    fn every_step_stays_in_range() {
        for values in 1..=12 {
            for current in 0..values {
                for amount in 1..values {
                    for add in [true, false] {
                        for at_end in [AtEnd::Wrap, AtEnd::Clamp] {
                            let next = step(add, amount, at_end).apply(current, values);
                            assert!(next < values);
                        }
                    }
                    let there = step(true, amount, AtEnd::Wrap).apply(current, values);
                    assert_eq!(
                        step(false, amount, AtEnd::Wrap).apply(there, values),
                        current
                    );
                }
            }
        }
    }

    #[test]
    fn conditions_evaluate() {
        let w = VariableId(1);
        let state = |v: VariableId| if v == V { 5 } else { 0b0110 };
        let cmp = |op, value| Condition::Compare {
            variable: V,
            op,
            value,
        };
        assert!(cmp(Comparison::Eq, 5).holds(&state));
        assert!(!cmp(Comparison::Ne, 5).holds(&state));
        assert!(cmp(Comparison::Lt, 6).holds(&state));
        assert!(!cmp(Comparison::Lt, 5).holds(&state));
        assert!(cmp(Comparison::Le, 5).holds(&state));
        assert!(cmp(Comparison::Gt, 4).holds(&state));
        assert!(cmp(Comparison::Ge, 5).holds(&state));
        assert!(!cmp(Comparison::Ge, 6).holds(&state));
        let bits = |mask| Condition::AnyBits { variable: w, mask };
        assert!(bits(0b0100).holds(&state));
        assert!(!bits(0b1001).holds(&state));
        let both = Condition::And(vec![cmp(Comparison::Eq, 5), bits(0b0010)]);
        assert!(both.holds(&state));
        assert!(!Condition::Not(Box::new(both.clone())).holds(&state));
        let either = Condition::Or(vec![cmp(Comparison::Eq, 4), bits(0b0001)]);
        assert!(!either.holds(&state));
        let mut read = BTreeSet::new();
        Condition::Or(vec![both, either]).variables(&mut read);
        assert_eq!(read, BTreeSet::from([V, w]));
    }
}
