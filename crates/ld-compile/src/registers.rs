//! Game state in the general parameter registers (GPRMs).
//!
//! The DVD VM has 16 registers of 16 bits, `g0`–`g15`. The authoring backend may keep
//! some for itself ([`Limits::reserved_gprms`]); the program keeps the lowest four for
//! its own use ([`ProgramRegister`]); the rest hold the game state. [`allocate`] gives
//! each IR variable a [`Field`]: a run of bits in one register, as wide as its range
//! needs, never split across two registers. The fields' [`Set`] helpers read and write
//! a field with the VM's register arithmetic, one instruction per [`Set`].
//!
//! # Sharing bits
//!
//! Two [`Life::Local`] variables may share bits when they never both hold a value that
//! will be read: each is read only in its own scenes, neither is used (read or
//! written) in the other's scenes, and their scene lists are disjoint. Entering a
//! variable's scenes from outside resets it, so whatever the other left in the shared
//! bits is overwritten before it is read. Every other variable has bits of its own.
//!
//! # Order
//!
//! Variables are placed first fit, in an order fixed by the disc alone: progress
//! variables (the save-code fields) first, then other game-long ones, then local ones.
//! Within each, variables that one action or one scene's entry changes together are
//! placed one after the other, so they tend to share a register; the larger groups and
//! the wider variables come first, and the variable ID breaks every tie.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ld_ir::{Condition, Disc, Effect, Life, SceneId, VariableId};
use serde::Serialize;
use serde_json::{Value, json};

use crate::limits::Limits;
use crate::program::CompileError;

/// The number of general parameter registers.
pub const GPRMS: u8 = 16;

/// A set of general parameter registers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Gprms(u16);

impl Gprms {
    /// No register.
    pub const NONE: Gprms = Gprms(0);

    /// The registers `first` to `last`, both included.
    pub const fn range(first: u8, last: u8) -> Gprms {
        assert!(first <= last && last < GPRMS);
        let up_to_last = if last == GPRMS - 1 {
            u16::MAX
        } else {
            (1u16 << (last + 1)) - 1
        };
        Gprms(up_to_last & !((1u16 << first) - 1))
    }

    /// Whether `gprm` is in the set.
    pub const fn contains(self, gprm: u8) -> bool {
        gprm < GPRMS && self.0 & (1 << gprm) != 0
    }

    /// The set with `gprm` added.
    pub const fn with(self, gprm: u8) -> Gprms {
        assert!(gprm < GPRMS);
        Gprms(self.0 | 1 << gprm)
    }

    /// The number of registers in the set.
    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// Whether the set is empty.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The registers, lowest first.
    pub fn iter(self) -> impl Iterator<Item = u8> {
        (0..GPRMS).filter(move |&g| self.contains(g))
    }
}

impl fmt::Display for Gprms {
    /// Lists the registers as `g0–g2, g5`, or `none`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut runs: Vec<(u8, u8)> = Vec::new();
        for g in self.iter() {
            match runs.last_mut() {
                Some((_, last)) if *last + 1 == g => *last = g,
                _ => runs.push((g, g)),
            }
        }
        if runs.is_empty() {
            return f.write_str("none");
        }
        for (i, (first, last)) in runs.into_iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            if first == last {
                write!(f, "g{first}")?;
            } else {
                write!(f, "g{first}–g{last}")?;
            }
        }
        Ok(())
    }
}

/// The registers the program keeps for itself, whatever the backend: always `g0`–`g3`,
/// so that they stay put when a backend frees registers of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProgramRegister {
    /// `g0`: the scene play is in, for the dispatcher that goes back to it.
    Scene,
    /// `g1`: scratch for reading fields, compare chains and arithmetic, and for the
    /// native writer's jumps between titlesets. The [`Field`] helpers that need a
    /// second register use it.
    Scratch,
    /// `g2`: the first word of the save code being entered, symbol by symbol, or the
    /// symbol of the code being shown.
    SaveCode,
    /// `g3`: the rest of the save code being entered, its second word.
    SaveCodeRest,
}

impl ProgramRegister {
    /// Every program register, in register order.
    pub const ALL: [ProgramRegister; 4] = [
        ProgramRegister::Scene,
        ProgramRegister::Scratch,
        ProgramRegister::SaveCode,
        ProgramRegister::SaveCodeRest,
    ];

    /// The register.
    pub const fn gprm(self) -> u8 {
        self as u8
    }

    /// All the program registers.
    pub const fn all() -> Gprms {
        Gprms::range(0, ProgramRegister::ALL.len() as u8 - 1)
    }
}

/// A register arithmetic operation of the DVD VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SetOp {
    /// Replace the register's value.
    Mov,
    /// Exchange the values of two registers; the operand must be a register.
    Swap,
    /// Add, stopping at `0xffff`.
    Add,
    /// Subtract, stopping at 0.
    Sub,
    /// Multiply, stopping at `0xffff`.
    Mul,
    /// Divide, rounding down; dividing by 0 gives `0xffff`.
    Div,
    /// Remainder; by 0 it gives `0xffff`.
    Mod,
    /// Bitwise and.
    And,
    /// Bitwise or.
    Or,
    /// Bitwise exclusive or.
    Xor,
}

/// The second operand of a [`Set`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operand {
    /// The value of a register.
    Gprm(u8),
    /// A constant.
    Constant(u16),
}

/// One VM instruction: `gprm = gprm op operand`, or `gprm = operand` for [`SetOp::Mov`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Set {
    /// The register written.
    pub gprm: u8,
    /// The operation.
    pub op: SetOp,
    /// The second operand.
    pub operand: Operand,
}

impl Set {
    pub(crate) fn constant(gprm: u8, op: SetOp, value: u16) -> Set {
        Set {
            gprm,
            op,
            operand: Operand::Constant(value),
        }
    }

    pub(crate) fn register(gprm: u8, op: SetOp, from: u8) -> Set {
        Set {
            gprm,
            op,
            operand: Operand::Gprm(from),
        }
    }

    /// Runs the instruction on `gprms` as a DVD player does: results that would leave
    /// 0 to `0xffff` stop at the end of the range. A swap with a constant sets the
    /// register to it.
    pub fn apply(&self, gprms: &mut [u16; GPRMS as usize]) {
        let b = match self.operand {
            Operand::Gprm(g) => gprms[usize::from(g)],
            Operand::Constant(c) => c,
        };
        if let (SetOp::Swap, Operand::Gprm(g)) = (self.op, self.operand) {
            gprms.swap(usize::from(self.gprm), usize::from(g));
            return;
        }
        let a = &mut gprms[usize::from(self.gprm)];
        *a = match self.op {
            SetOp::Mov | SetOp::Swap => b,
            SetOp::Add => a.saturating_add(b),
            SetOp::Sub => a.saturating_sub(b),
            SetOp::Mul => a.saturating_mul(b),
            SetOp::Div => a.checked_div(b).unwrap_or(u16::MAX),
            SetOp::Mod => a.checked_rem(b).unwrap_or(u16::MAX),
            SetOp::And => *a & b,
            SetOp::Or => *a | b,
            SetOp::Xor => *a ^ b,
        };
    }
}

/// Where a variable is kept: `width` bits of register `gprm` from bit `offset` (bit 0
/// the least significant), holding the value as a plain binary number.
///
/// Each helper returns the instructions that do one thing to the field; every
/// instruction is one VM command, so their number is what the thing costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Field {
    /// The register.
    pub gprm: u8,
    /// The lowest bit.
    pub offset: u8,
    /// The number of bits, 1 to 16.
    pub width: u8,
    /// No other variable that can hold a value at the same time is in the register, so
    /// a write may replace the whole register.
    pub exclusive: bool,
    /// Every other field in the register lies within this one's bits, so the
    /// register's other bits are always 0 and a read needs no mask.
    pub alone: bool,
}

impl Field {
    /// The field's bits in the register.
    pub fn mask(&self) -> u16 {
        self.low_mask() << self.offset
    }

    fn low_mask(&self) -> u16 {
        u16::MAX >> (GPRMS - self.width)
    }

    /// `2^offset`, which shifts by the offset when multiplied or divided by.
    fn shift(&self) -> u16 {
        1 << self.offset
    }

    /// The value the field holds in `gprms`.
    pub fn value(&self, gprms: &[u16; GPRMS as usize]) -> u16 {
        (gprms[usize::from(self.gprm)] >> self.offset) & self.low_mask()
    }

    /// Puts the field's value into `into`, as a number from bit 0: one to three
    /// instructions. `into` must be another register.
    pub fn read(&self, into: u8) -> Vec<Set> {
        assert_ne!(into, self.gprm, "a field is read into another register");
        let mut out = vec![Set::register(into, SetOp::Mov, self.gprm)];
        if !self.alone && self.offset + self.width < GPRMS {
            out.push(Set::constant(
                into,
                SetOp::And,
                if self.offset == 0 {
                    self.low_mask()
                } else {
                    self.mask()
                },
            ));
        }
        if self.offset > 0 {
            out.push(Set::constant(into, SetOp::Div, self.shift()));
        }
        out
    }

    /// Puts the field's bits into `into`, where they are in the field's register, and 0
    /// in every other bit: one or two instructions. Comparing the result with
    /// `value << offset` compares the field with `value`, for every comparison. `into`
    /// must be another register.
    pub fn isolate(&self, into: u8) -> Vec<Set> {
        assert_ne!(into, self.gprm, "a field is read into another register");
        let mut out = vec![Set::register(into, SetOp::Mov, self.gprm)];
        if !self.alone {
            out.push(Set::constant(into, SetOp::And, self.mask()));
        }
        out
    }

    /// Sets the field to `value`, which must fit in it: one or two instructions.
    pub fn set(&self, value: u16) -> Vec<Set> {
        assert!(value <= self.low_mask(), "{value} does not fit the field");
        let bits = value << self.offset;
        if self.exclusive {
            vec![Set::constant(self.gprm, SetOp::Mov, bits)]
        } else if bits == 0 {
            vec![Set::constant(self.gprm, SetOp::And, !self.mask())]
        } else if bits == self.mask() {
            vec![Set::constant(self.gprm, SetOp::Or, bits)]
        } else {
            vec![
                Set::constant(self.gprm, SetOp::And, !self.mask()),
                Set::constant(self.gprm, SetOp::Or, bits),
            ]
        }
    }

    /// Flips the field between 0 and 1, for a field that holds one of them: one
    /// instruction.
    pub fn toggle(&self) -> Vec<Set> {
        self.flip(1)
    }

    /// Flips the bits of `mask` in the field, which must lie within it: one
    /// instruction.
    pub fn flip(&self, mask: u16) -> Vec<Set> {
        vec![Set::constant(self.gprm, SetOp::Xor, mask << self.offset)]
    }

    /// Sets the field to the value in `from`, a number from bit 0 that must fit in the
    /// field: one to three instructions. `from` must be another register; its value is
    /// lost.
    pub fn write(&self, from: u8) -> Vec<Set> {
        assert_ne!(from, self.gprm, "a field is written from another register");
        let mut out = Vec::new();
        if self.exclusive {
            out.push(Set::register(self.gprm, SetOp::Mov, from));
            if self.offset > 0 {
                out.push(Set::constant(self.gprm, SetOp::Mul, self.shift()));
            }
        } else {
            out.push(Set::constant(self.gprm, SetOp::And, !self.mask()));
            if self.offset > 0 {
                out.push(Set::constant(from, SetOp::Mul, self.shift()));
            }
            out.push(Set::register(self.gprm, SetOp::Or, from));
        }
        out
    }
}

/// The registers of a disc: the program's, the backend's, and a field for each
/// variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allocation {
    /// The registers the backend keeps for itself.
    pub reserved: Gprms,
    /// The registers left for game state.
    pub game: Gprms,
    /// Each variable's field.
    pub fields: BTreeMap<VariableId, Field>,
    /// Each register's value when play starts: the initial values of the variables
    /// that can be read before they are reset.
    pub initial: [u16; GPRMS as usize],
}

impl Allocation {
    /// The field of `variable`, if the disc has it.
    pub fn field(&self, variable: VariableId) -> Option<&Field> {
        self.fields.get(&variable)
    }

    /// The instructions that give every register its value at the start of play, as
    /// players start every register at 0: one per register that starts elsewhere.
    pub fn initialise(&self) -> Vec<Set> {
        (0..GPRMS)
            .filter(|&g| self.initial[usize::from(g)] != 0)
            .map(|g| Set::constant(g, SetOp::Mov, self.initial[usize::from(g)]))
            .collect()
    }

    /// The registers holding at least one field.
    pub fn state_gprms(&self) -> Gprms {
        self.fields
            .values()
            .fold(Gprms::NONE, |set, field| set.with(field.gprm))
    }

    /// The bits of `gprm` that some field uses.
    pub fn used_bits(&self, gprm: u8) -> u16 {
        self.fields
            .values()
            .filter(|f| f.gprm == gprm)
            .fold(0, |bits, f| bits | f.mask())
    }

    /// The bits the fields take, counting shared bits once.
    pub fn bits_used(&self) -> u32 {
        self.game
            .iter()
            .map(|g| self.used_bits(g).count_ones())
            .sum()
    }

    /// The bits the variables need, counting shared bits once for each variable.
    pub fn variable_bits(&self) -> u32 {
        self.fields.values().map(|f| u32::from(f.width)).sum()
    }

    /// The bits the registers left for game state hold.
    pub fn bits_available(&self) -> u32 {
        16 * self.game.len() as u32
    }

    /// One line on how full the registers are.
    pub fn summary(&self) -> String {
        format!(
            "{} variables in {} registers, {} of {} bits used ({} before sharing); \
             program {}, backend {}",
            self.fields.len(),
            self.state_gprms().len(),
            self.bits_used(),
            self.bits_available(),
            self.variable_bits(),
            ProgramRegister::all(),
            self.reserved,
        )
    }

    /// The report on the registers: what each register is for, the bits used in each
    /// and in all, and the fields; as pretty-printed JSON with object keys in sorted
    /// order and a trailing newline.
    pub fn to_json(&self) -> String {
        let gprms: Vec<Value> = (0..GPRMS)
            .map(|g| {
                if let Some(&role) = ProgramRegister::ALL.iter().find(|r| r.gprm() == g) {
                    json!({ "gprm": g, "use": "program", "role": role })
                } else if self.reserved.contains(g) {
                    json!({ "gprm": g, "use": "backend" })
                } else {
                    let fields: Vec<Value> = self
                        .fields
                        .iter()
                        .filter(|(_, f)| f.gprm == g)
                        .map(|(id, f)| {
                            json!({
                                "variable": id.0,
                                "offset": f.offset,
                                "width": f.width,
                            })
                        })
                        .collect();
                    json!({
                        "gprm": g,
                        "use": "game",
                        "bits_used": self.used_bits(g).count_ones(),
                        "fields": fields,
                    })
                }
            })
            .collect();
        let report = json!({
            "gprms": gprms,
            "variables": self.fields.len(),
            "variable_bits": self.variable_bits(),
            "bits_used": self.bits_used(),
            "bits_available": self.bits_available(),
        });
        let mut text = serde_json::to_string_pretty(&report).expect("a Value always serialises");
        text.push('\n');
        text
    }
}

/// What the allocation needs to know of a variable.
struct Need {
    id: VariableId,
    width: u8,
    /// 0 for progress, 1 for the rest of the game, 2 for local.
    class: u8,
    /// The scenes of a local variable read only in them; `None` if it may not share.
    shares_in: Option<BTreeSet<SceneId>>,
    /// The scenes that read or write it, and its own scenes.
    used_in: BTreeSet<SceneId>,
    initial: u16,
}

impl Need {
    /// Whether the two variables may share bits: each is read only in its scenes, and
    /// is neither used in the other's scenes nor shares a scene with it.
    fn may_share(&self, other: &Need) -> bool {
        match (&self.shares_in, &other.shares_in) {
            (Some(mine), Some(theirs)) => {
                mine.is_disjoint(&other.used_in) && theirs.is_disjoint(&self.used_in)
            }
            _ => false,
        }
    }
}

/// The bits a variable of `values` values needs: at least one.
fn width(values: u16) -> u8 {
    let largest = values.saturating_sub(1);
    (16 - largest.leading_zeros() as u8).max(1)
}

fn effect_variables(effects: &[Effect]) -> impl Iterator<Item = VariableId> + '_ {
    effects.iter().map(Effect::variable)
}

fn condition_variables(condition: &Condition) -> BTreeSet<VariableId> {
    let mut read = BTreeSet::new();
    condition.variables(&mut read);
    read
}

/// Gives each variable of `disc`, which must be valid, a field in the registers that
/// `limits` leave to game state.
///
/// Fails with [`CompileError::TooManyStateBits`] at the first variable that does not
/// fit.
///
/// # Panics
///
/// If the backend reserves one of the program's registers.
pub fn allocate(disc: &Disc, limits: &Limits) -> Result<Allocation, CompileError> {
    let reserved = limits.reserved_gprms;
    assert!(
        ProgramRegister::all().iter().all(|g| !reserved.contains(g)),
        "the backend reserves one of the program's registers"
    );
    let game: Vec<u8> = (0..GPRMS)
        .filter(|&g| !reserved.contains(g) && !ProgramRegister::all().contains(g))
        .collect();

    // Where each variable is read and used, and which are changed together.
    let mut read_in: BTreeMap<VariableId, BTreeSet<SceneId>> = BTreeMap::new();
    let mut used_in: BTreeMap<VariableId, BTreeSet<SceneId>> = BTreeMap::new();
    let mut together: Vec<Vec<VariableId>> = Vec::new();
    for scene in &disc.scenes {
        let mut reads = BTreeSet::new();
        for variant in &scene.variants {
            reads.extend(condition_variables(&variant.when));
        }
        for button in &scene.buttons {
            if let Some(when) = &button.when {
                reads.extend(condition_variables(when));
            }
            together.push(effect_variables(&button.action.effects).collect());
        }
        together.push(effect_variables(&scene.on_enter).collect());
        for &v in &reads {
            read_in.entry(v).or_default().insert(scene.id);
        }
        let writes = scene
            .on_enter
            .iter()
            .chain(scene.buttons.iter().flat_map(|b| &b.action.effects))
            .map(Effect::variable);
        for v in reads.iter().copied().chain(writes) {
            used_in.entry(v).or_default().insert(scene.id);
        }
    }

    let mut variables: Vec<&ld_ir::Variable> = disc.variables.iter().collect();
    variables.sort_by_key(|v| v.id);
    let needs: BTreeMap<VariableId, Need> = variables
        .iter()
        .map(|v| {
            let mut used = used_in.remove(&v.id).unwrap_or_default();
            let (class, shares_in) = match &v.life {
                Life::Progress => (0, None),
                Life::Game => (1, None),
                Life::Local(scenes) => {
                    let scenes: BTreeSet<SceneId> = scenes.iter().copied().collect();
                    used.extend(&scenes);
                    let reads = read_in.get(&v.id);
                    let contained = reads.is_none_or(|r| r.is_subset(&scenes));
                    (2, contained.then_some(scenes))
                }
            };
            let need = Need {
                id: v.id,
                width: width(v.values),
                class,
                shares_in,
                used_in: used,
                initial: v.initial,
            };
            (v.id, need)
        })
        .collect();

    // Groups of variables changed together, within one class, each named by its
    // smallest ID.
    let mut group: BTreeMap<VariableId, VariableId> = needs.keys().map(|&id| (id, id)).collect();
    fn root(group: &BTreeMap<VariableId, VariableId>, mut id: VariableId) -> VariableId {
        while group[&id] != id {
            id = group[&id];
        }
        id
    }
    for changed in &together {
        let known: Vec<VariableId> = changed
            .iter()
            .copied()
            .filter(|v| needs.contains_key(v))
            .collect();
        for (i, &v) in known.iter().enumerate() {
            let Some(&first) = known[..i]
                .iter()
                .find(|&&u| needs[&u].class == needs[&v].class)
            else {
                continue;
            };
            let (a, b) = (root(&group, first), root(&group, v));
            group.insert(a.max(b), a.min(b));
        }
    }
    let mut groups: BTreeMap<VariableId, Vec<&Need>> = BTreeMap::new();
    for need in needs.values() {
        groups.entry(root(&group, need.id)).or_default().push(need);
    }
    let mut groups: Vec<(VariableId, Vec<&Need>)> = groups.into_iter().collect();
    for (_, members) in &mut groups {
        members.sort_by_key(|n| (std::cmp::Reverse(n.width), n.id));
    }
    groups.sort_by_key(|(first, members)| {
        let bits: u32 = members.iter().map(|n| u32::from(n.width)).sum();
        (members[0].class, std::cmp::Reverse(bits), *first)
    });

    // First fit, register by register and bit by bit.
    let mut placed: BTreeMap<u8, Vec<(&Need, u8)>> = BTreeMap::new();
    for need in groups.iter().flat_map(|(_, members)| members) {
        let spot = game.iter().find_map(|&g| {
            let here = placed.get(&g).map_or(&[][..], Vec::as_slice);
            (0..=GPRMS - need.width)
                .find(|&offset| {
                    here.iter().all(|(other, at)| {
                        let apart = offset + need.width <= *at || at + other.width <= offset;
                        apart || need.may_share(other)
                    })
                })
                .map(|offset| (g, offset))
        });
        let Some((g, offset)) = spot else {
            let bits_used = placed
                .values()
                .map(|fields| {
                    fields
                        .iter()
                        .fold(0u16, |bits, (n, at)| {
                            bits | (u16::MAX >> (GPRMS - n.width)) << at
                        })
                        .count_ones()
                })
                .sum();
            return Err(CompileError::TooManyStateBits {
                variable: need.id,
                width: need.width,
                gprms: game.len(),
                bits_used,
            });
        };
        placed.entry(g).or_default().push((need, offset));
    }

    let mut fields = BTreeMap::new();
    let mut initial = [0u16; GPRMS as usize];
    for (&g, here) in &placed {
        for &(need, offset) in here {
            let exclusive = here
                .iter()
                .all(|(other, _)| other.id == need.id || need.may_share(other));
            let alone = here
                .iter()
                .all(|(other, at)| *at >= offset && at + other.width <= offset + need.width);
            fields.insert(
                need.id,
                Field {
                    gprm: g,
                    offset,
                    width: need.width,
                    exclusive,
                    alone,
                },
            );
            if need.shares_in.is_none() {
                initial[usize::from(g)] |= need.initial << offset;
            }
        }
    }
    Ok(Allocation {
        reserved,
        game: game.iter().fold(Gprms::NONE, |set, &g| set.with(g)),
        fields,
        initial,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ld_ir::{
        Action, Button, ButtonHint, ButtonId, ContentHash, MediaKind, MediaRef, Scene, SourceRect,
        SourceSize, Variable,
    };
    use proptest::prelude::*;

    const SCRATCH: u8 = ProgramRegister::Scratch.gprm();

    fn scene(id: u32) -> Scene {
        Scene {
            id: SceneId(id),
            still: MediaRef {
                hash: ContentHash([0; 32]),
                kind: MediaKind::Still,
            },
            variants: Vec::new(),
            on_enter: Vec::new(),
            buttons: Vec::new(),
            source_size: SourceSize {
                width: 544,
                height: 332,
            },
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        }
    }

    fn button(id: u32, to: u32, when: Option<Condition>, effects: Vec<Effect>) -> Button {
        Button {
            id: ButtonId(id),
            rect: SourceRect {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            },
            action: Action {
                effects,
                go_to: Some(SceneId(to)),
                clips: Vec::new(),
            },
            hint: ButtonHint::Other,
            when,
        }
    }

    fn variable(id: u32, values: u16, life: Life) -> Variable {
        Variable {
            id: VariableId(id),
            values,
            initial: 0,
            life,
        }
    }

    fn local(scenes: &[u32]) -> Life {
        Life::Local(scenes.iter().map(|&s| SceneId(s)).collect())
    }

    fn disc(scenes: u32, variables: Vec<Variable>) -> Disc {
        Disc {
            scenes: (0..scenes).map(scene).collect(),
            entry: SceneId(0),
            variables,
            checkpoints: None,
            pages: None,
            opening: Vec::new(),
        }
    }

    fn field(a: &Allocation, id: u32) -> Field {
        a.fields[&VariableId(id)]
    }

    #[test]
    fn widths_follow_ranges() {
        let widths: Vec<u8> = [1, 2, 3, 4, 5, 8, 9, 256, 257, u16::MAX]
            .map(width)
            .to_vec();
        assert_eq!(widths, [1, 1, 2, 2, 3, 3, 4, 8, 9, 16]);
    }

    #[test]
    fn register_sets() {
        assert_eq!(Gprms::range(13, 15).to_string(), "g13–g15");
        assert_eq!(Gprms::range(0, 15).len(), 16);
        assert_eq!(Gprms::range(4, 4).with(6).with(7).to_string(), "g4, g6–g7");
        assert_eq!(Gprms::NONE.to_string(), "none");
        assert_eq!(ProgramRegister::all().to_string(), "g0–g3");
    }

    #[test]
    fn the_program_and_the_backend_keep_their_registers() {
        let a = allocate(&disc(1, Vec::new()), &Limits::DVDAUTHOR).unwrap();
        assert_eq!(a.game, Gprms::range(4, 14));
        assert_eq!(a.reserved, Gprms::range(15, 15));
        assert_eq!(a.bits_available(), 176);
        let a = allocate(&disc(1, Vec::new()), &Limits::NATIVE).unwrap();
        assert_eq!(a.game, Gprms::range(4, 15));
        assert_eq!(a.bits_available(), 192);
    }

    fn mixed() -> Disc {
        let mut d = disc(
            4,
            vec![
                variable(1, 2, Life::Progress),
                variable(2, 300, Life::Game),
                variable(3, 6, Life::Game),
                variable(4, 32, local(&[1])),
                variable(5, 32, local(&[2])),
                variable(6, 2, Life::Progress),
                variable(7, 100, local(&[3])),
            ],
        );
        d.scenes[1].buttons.push(button(
            0,
            2,
            None,
            vec![
                Effect::Toggle {
                    variable: VariableId(6),
                },
                Effect::Set {
                    variable: VariableId(3),
                    value: 1,
                },
            ],
        ));
        d
    }

    #[test]
    fn packing_is_deterministic() {
        let d = mixed();
        let a = allocate(&d, &Limits::DVDAUTHOR).unwrap();
        assert_eq!(allocate(&d, &Limits::DVDAUTHOR).unwrap(), a);
        let mut reversed = d.clone();
        reversed.variables.reverse();
        assert_eq!(allocate(&reversed, &Limits::DVDAUTHOR).unwrap(), a);
        assert_eq!(
            a.to_json(),
            allocate(&d, &Limits::DVDAUTHOR).unwrap().to_json()
        );
        let at = |id| {
            let f = field(&a, id);
            (f.gprm, f.offset, f.width)
        };
        // Progress first, then the game's, then the local ones, which share bits.
        assert_eq!(at(1), (4, 0, 1));
        assert_eq!(at(6), (4, 1, 1));
        assert_eq!(at(2), (4, 2, 9));
        assert_eq!(at(3), (4, 11, 3));
        assert_eq!(at(7), (5, 0, 7));
        assert_eq!(at(4), (5, 0, 5));
        assert_eq!(at(5), (5, 0, 5));
        assert_eq!(a.bits_used(), 14 + 7);
        assert_eq!(a.variable_bits(), 14 + 17);
        assert_eq!(a.state_gprms(), Gprms::range(4, 5));
    }

    #[test]
    fn fields_never_straddle_registers() {
        let d = disc(1, (0..9).map(|i| variable(i, 32, Life::Game)).collect());
        let a = allocate(&d, &Limits::DVDAUTHOR).unwrap();
        let at: Vec<(u8, u8)> = a.fields.values().map(|f| (f.gprm, f.offset)).collect();
        assert_eq!(
            at,
            [
                (4, 0),
                (4, 5),
                (4, 10),
                (5, 0),
                (5, 5),
                (5, 10),
                (6, 0),
                (6, 5),
                (6, 10)
            ]
        );
    }

    #[test]
    fn too_many_bits_is_an_error() {
        let d = disc(
            1,
            (0..12).map(|i| variable(i, 40_000, Life::Game)).collect(),
        );
        let err = allocate(&d, &Limits::DVDAUTHOR).unwrap_err();
        assert!(
            matches!(
                err,
                CompileError::TooManyStateBits {
                    variable: VariableId(11),
                    width: 16,
                    gprms: 11,
                    bits_used: 176,
                }
            ),
            "{err}"
        );
        // Without the backend's registers, they fit.
        allocate(&d, &Limits::NATIVE).unwrap();
    }

    #[test]
    fn local_variables_share_only_when_never_live_together() {
        let lives = || {
            vec![
                variable(1, 200, local(&[1])),
                variable(2, 200, local(&[2])),
                variable(3, 200, local(&[1, 3])),
            ]
        };
        // 1 and 2 share; 3 shares 1's scene 1, but may share with 2.
        let a = allocate(&disc(4, lives()), &Limits::DVDAUTHOR).unwrap();
        assert_eq!(field(&a, 1).gprm, field(&a, 2).gprm);
        assert_eq!(field(&a, 1).offset, field(&a, 2).offset);
        assert_eq!(field(&a, 3).gprm, field(&a, 1).gprm);
        assert_eq!(field(&a, 3).offset, 8);
        assert!(!field(&a, 1).exclusive && field(&a, 2).exclusive);
        assert!(!field(&a, 1).alone && !field(&a, 2).alone);

        // Read outside its scenes, 2 keeps its value there and shares with nothing.
        let mut d = disc(4, lives());
        d.scenes[3].buttons.push(button(
            0,
            0,
            Some(Condition::equals(VariableId(2), 1)),
            Vec::new(),
        ));
        let a = allocate(&d, &Limits::DVDAUTHOR).unwrap();
        assert!(apart(field(&a, 2), field(&a, 1)));
        assert!(apart(field(&a, 2), field(&a, 3)));

        // Written in 1's scene, 2 would overwrite 1 there.
        let mut d = disc(4, lives());
        d.scenes[1].buttons.push(button(
            0,
            2,
            None,
            vec![Effect::Set {
                variable: VariableId(2),
                value: 5,
            }],
        ));
        let a = allocate(&d, &Limits::DVDAUTHOR).unwrap();
        assert!(apart(field(&a, 2), field(&a, 1)));
    }

    /// Whether two fields share no bit.
    fn apart(a: Field, b: Field) -> bool {
        a.gprm != b.gprm || a.mask() & b.mask() == 0
    }

    #[test]
    fn variables_changed_together_are_placed_together() {
        let mut d = disc(
            2,
            vec![
                variable(1, 512, Life::Game),
                variable(2, 512, Life::Game),
                variable(3, 128, Life::Game),
            ],
        );
        d.scenes[1].on_enter = vec![
            Effect::Set {
                variable: VariableId(3),
                value: 1,
            },
            Effect::Set {
                variable: VariableId(2),
                value: 1,
            },
        ];
        let a = allocate(&d, &Limits::DVDAUTHOR).unwrap();
        assert_eq!(field(&a, 2).gprm, 4);
        assert_eq!(field(&a, 3).gprm, 4);
        assert_eq!(field(&a, 1).gprm, 5);
    }

    #[test]
    fn initial_values_of_game_long_variables_are_set_at_the_start() {
        let mut d = disc(
            2,
            vec![
                variable(1, 4, Life::Progress),
                variable(2, 4, Life::Game),
                variable(3, 4, local(&[1])),
            ],
        );
        for (v, initial) in d.variables.iter_mut().zip([1, 3, 2]) {
            v.initial = initial;
        }
        let a = allocate(&d, &Limits::DVDAUTHOR).unwrap();
        assert_eq!(a.initialise(), [Set::constant(4, SetOp::Mov, 1 | 3 << 2)]);
    }

    fn costs(f: &Field) -> [usize; 5] {
        [
            f.read(SCRATCH).len(),
            f.isolate(SCRATCH).len(),
            f.set(1).len(),
            f.toggle().len(),
            f.write(SCRATCH).len(),
        ]
    }

    #[test]
    fn helper_instruction_counts() {
        let shared = |offset, width| Field {
            gprm: 5,
            offset,
            width,
            exclusive: false,
            alone: false,
        };
        assert_eq!(costs(&shared(4, 3)), [3, 2, 2, 1, 3]);
        assert_eq!(costs(&shared(0, 3)), [2, 2, 2, 1, 2]);
        assert_eq!(costs(&shared(13, 3)), [2, 2, 2, 1, 3]);
        assert_eq!(shared(4, 3).set(0).len(), 1);
        assert_eq!(shared(4, 3).set(7).len(), 1);
        let only = Field {
            exclusive: true,
            alone: true,
            ..shared(0, 3)
        };
        assert_eq!(costs(&only), [1, 1, 1, 1, 1]);
        let only_high = Field {
            exclusive: true,
            alone: true,
            ..shared(4, 3)
        };
        assert_eq!(costs(&only_high), [2, 1, 1, 1, 2]);
    }

    #[test]
    fn a_flip_changes_only_its_bits_of_the_field() {
        let f = Field {
            gprm: 5,
            offset: 4,
            width: 8,
            exclusive: false,
            alone: false,
        };
        let mut g = [0; 16];
        g[5] = 0xF00F | 0b1010_0101 << 4;
        for set in f.flip(0b0110_0001) {
            set.apply(&mut g);
        }
        assert_eq!(g[5], 0xF00F | 0b1100_0100 << 4);
        assert_eq!(f.value(&g), 0b1100_0100);
    }

    #[test]
    fn set_instructions_saturate_as_players_do() {
        let run = |op, a, b| {
            let mut g = [0; 16];
            g[3] = a;
            Set::constant(3, op, b).apply(&mut g);
            g[3]
        };
        assert_eq!(run(SetOp::Add, 0xfff0, 0x20), 0xffff);
        assert_eq!(run(SetOp::Sub, 3, 5), 0);
        assert_eq!(run(SetOp::Mul, 0x100, 0x100), 0xffff);
        assert_eq!(run(SetOp::Div, 7, 0), 0xffff);
        assert_eq!(run(SetOp::Mod, 7, 0), 0xffff);
        assert_eq!(run(SetOp::Div, 7, 2), 3);
        assert_eq!(run(SetOp::Mod, 7, 2), 1);
        assert_eq!(run(SetOp::Xor, 0b101, 0b110), 0b011);
    }

    /// The kinds of variable the property test makes.
    #[derive(Clone, Debug)]
    enum Kind {
        Progress,
        Game,
        /// Local to the scenes of a bit set.
        Local(u8),
        /// Local to the scenes of a bit set, but read in another scene too.
        ReadOutside(u8),
        /// Local to the scenes of a bit set, and written (to no effect) in another
        /// scene too.
        WrittenOutside(u8),
    }

    const SCENES: u32 = 6;

    fn kind() -> impl Strategy<Value = Kind> {
        prop_oneof![
            Just(Kind::Progress),
            Just(Kind::Game),
            (1u8..64).prop_map(Kind::Local),
            (1u8..63).prop_map(Kind::ReadOutside),
            (1u8..63).prop_map(Kind::WrittenOutside),
            (1u8..64).prop_map(Kind::Local),
        ]
    }

    fn values() -> impl Strategy<Value = u16> {
        prop_oneof![2u16..=4, 1u16..=600, 1u16..=u16::MAX]
    }

    fn scenes_of(bits: u8) -> Vec<u32> {
        (0..SCENES).filter(|s| bits & 1 << s != 0).collect()
    }

    /// A disc of [`SCENES`] scenes with the variables; each variable's scenes if it is
    /// local; and the scenes in which each may be written.
    #[allow(clippy::type_complexity)]
    fn make_disc(
        vars: &[(Kind, u16, u16)],
    ) -> (Disc, Vec<Option<Vec<u32>>>, Vec<Option<Vec<u32>>>) {
        let mut d = disc(SCENES, Vec::new());
        let mut lists = Vec::new();
        let mut writable = Vec::new();
        for (id, (kind, values, initial)) in (0u32..).zip(vars) {
            let (life, list) = match kind {
                Kind::Progress => (Life::Progress, None),
                Kind::Game => (Life::Game, None),
                Kind::Local(bits) | Kind::ReadOutside(bits) | Kind::WrittenOutside(bits) => {
                    let list = scenes_of(*bits);
                    (local(&list), Some(list))
                }
            };
            let mut write_in = list.clone();
            if let Kind::WrittenOutside(bits) = kind {
                let outside = (0..SCENES).find(|s| bits & 1 << s == 0).unwrap();
                let at = &mut d.scenes[outside as usize];
                let number = at.buttons.len() as u32;
                at.buttons.push(button(
                    number,
                    0,
                    None,
                    vec![Effect::Set {
                        variable: VariableId(id),
                        value: 0,
                    }],
                ));
                write_in.as_mut().unwrap().push(outside);
            }
            if let Kind::ReadOutside(bits) = kind {
                let outside = (0..SCENES).find(|s| bits & 1 << s == 0).unwrap();
                let at = &mut d.scenes[outside as usize];
                let number = at.buttons.len() as u32;
                at.buttons.push(button(
                    number,
                    0,
                    Some(Condition::equals(VariableId(id), 0)),
                    Vec::new(),
                ));
            }
            d.variables.push(Variable {
                id: VariableId(id),
                values: *values,
                initial: initial % values,
                life,
            });
            lists.push(list);
            writable.push(write_in);
        }
        (d, lists, writable)
    }

    proptest! {
        #![proptest_config(ProptestConfig {
            cases: 2000,
            failure_persistence: None,
            ..ProptestConfig::default()
        })]

        /// With no more variables than registers every set fits. Play moves between
        /// scenes, resetting the local variables it enters, and writes variables where
        /// they may be written; every variable that holds a value reads back the last
        /// one written, by every helper, and no register outside the game's changes
        /// except the scratch register.
        #[test]
        fn fields_read_back_what_was_written(
            vars in prop::collection::vec((kind(), values(), any::<u16>()), 1..=9),
            free_backend in any::<bool>(),
            steps in prop::collection::vec((0u8..4, any::<u16>(), any::<u16>()), 0..80),
        ) {
            let (d, lists, writable) = make_disc(&vars);
            let limits = if free_backend { Limits::NATIVE } else { Limits::DVDAUTHOR };
            let a = allocate(&d, &limits).unwrap();
            prop_assert_eq!(a.fields.len(), vars.len());
            for f in a.fields.values() {
                prop_assert!(a.game.contains(f.gprm));
                prop_assert!(f.offset + f.width <= GPRMS);
            }

            let mut gprms = [0u16; GPRMS as usize];
            for g in 0..GPRMS {
                if !a.game.contains(g) {
                    gprms[usize::from(g)] = 0xa5a5 ^ u16::from(g);
                }
            }
            for set in a.initialise() {
                set.apply(&mut gprms);
            }
            let outside = gprms;
            let run = |sets: Vec<Set>, gprms: &mut [u16; 16]| {
                for s in sets {
                    s.apply(gprms);
                }
            };
            let mut state: Vec<u16> = d.variables.iter().map(|v| v.initial).collect();
            let in_list = |i: usize, s: u32| lists[i].as_ref().is_none_or(|l| l.contains(&s));
            let mut here: Option<u32> = None;
            let enter = |to: u32, here: &mut Option<u32>, state: &mut Vec<u16>, gprms: &mut [u16; 16]| {
                for (i, v) in d.variables.iter().enumerate() {
                    if lists[i].is_some() && in_list(i, to) && !here.is_some_and(|h| in_list(i, h)) {
                        state[i] = v.initial;
                        run(a.fields[&v.id].set(v.initial), gprms);
                    }
                }
                *here = Some(to);
            };
            enter(0, &mut here, &mut state, &mut gprms);

            for (op, x, y) in steps {
                let at = here.unwrap();
                if op == 0 {
                    enter(u32::from(x) % SCENES, &mut here, &mut state, &mut gprms);
                } else {
                    let i = usize::from(x) % vars.len();
                    let v = &d.variables[i];
                    if !writable[i].as_ref().is_none_or(|l| l.contains(&at)) {
                        continue;
                    }
                    let f = a.fields[&v.id];
                    let value = y % v.values;
                    state[i] = match op {
                        1 => {
                            run(f.set(value), &mut gprms);
                            value
                        }
                        2 => {
                            gprms[usize::from(SCRATCH)] = value;
                            run(f.write(SCRATCH), &mut gprms);
                            value
                        }
                        _ if v.values == 2 => {
                            run(f.toggle(), &mut gprms);
                            state[i] ^ 1
                        }
                        _ => {
                            run(f.set(value), &mut gprms);
                            value
                        }
                    };
                }
                check_state(&a, &d, &lists, &state, here.unwrap(), &mut gprms, &outside)?;
            }
        }
    }

    /// Checks that every variable that holds a value in scene `at` reads back as
    /// `state` says, and that only game registers and the scratch register changed.
    fn check_state(
        a: &Allocation,
        d: &Disc,
        lists: &[Option<Vec<u32>>],
        state: &[u16],
        at: u32,
        gprms: &mut [u16; 16],
        outside: &[u16; 16],
    ) -> Result<(), TestCaseError> {
        for (i, v) in d.variables.iter().enumerate() {
            let shares = d.scenes.iter().all(|s| {
                s.buttons.iter().all(|b| {
                    b.when
                        .as_ref()
                        .is_none_or(|c| !condition_variables(c).contains(&v.id))
                })
            });
            let live = match &lists[i] {
                Some(list) if shares => list.contains(&at),
                _ => true,
            };
            if !live {
                continue;
            }
            let f = a.fields[&v.id];
            prop_assert_eq!(f.value(gprms), state[i], "{} in scene {}", v.id, at);
            let mut copy = *gprms;
            for s in f.read(SCRATCH) {
                s.apply(&mut copy);
            }
            prop_assert_eq!(copy[usize::from(SCRATCH)], state[i]);
            let mut copy = *gprms;
            for s in f.isolate(SCRATCH) {
                s.apply(&mut copy);
            }
            prop_assert_eq!(copy[usize::from(SCRATCH)], state[i] << f.offset);
        }
        for g in 0..GPRMS {
            if !a.game.contains(g) && g != SCRATCH {
                prop_assert_eq!(gprms[usize::from(g)], outside[usize::from(g)], "g{}", g);
            }
        }
        Ok(())
    }
}
