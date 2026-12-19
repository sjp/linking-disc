//! Showing the save code of the state play is in, one symbol per screen.
//!
//! Each symbol is a scene of the disc's own ([`SceneId::save_code`]): a screen for each
//! value the symbol's bits can take ([`SaveCodes::symbol_bits`]), "Code symbol 2 of 5"
//! over the symbol in large type, with *Next*, *Pause menu* and *Resume*, and a chain
//! of commands, which entering the scene runs. The chain works the symbol out from the
//! state registers into `g2` ([`ProgramRegister::SaveCode`]), with `g1` as scratch, and
//! a compare tree on `g2` then shows the screen of its value. The pause menu's *Get save
//! code* enters the first symbol's scene, and each *Next* the next one's. That is 32 ×
//! the code's length screens at most, whatever the number of states. Each screen sets
//! `g1` and `g2` back to 0 before it is shown, so that the registers leave it as they
//! would any other screen.
//!
//! A payload symbol is the sum of the pieces of the fields that lie in its bits: for
//! each, the field's bits are masked out of their register into `g1` and moved to
//! their place in the symbol by a division or a multiplication by a power of two. The
//! check symbol is the sum of the same pieces of every payload symbol, each multiplied
//! by its symbol's weight, modulo 32. The scene field is the checkpoint the scene play
//! was last in names ([`Checkpoints::named_in`]), found from the scene register `g0`:
//! the scenes are numbered in order, so it is a run of compares, one per change of
//! checkpoint along the scenes.

use ld_ir::{
    Action, Button, ButtonHint, ButtonId, Checkpoints, Comparison, Disc, Scene, SceneId, SourceRect,
};
use ld_media::{SCREEN_SIZE, TextScreen};

use crate::program::{Command, MenuRef, Test};
use crate::registers::{Allocation, ProgramRegister, Set, SetOp};
use crate::remote::ScreenStill;
use crate::savecode::{ALPHABET, Item, SYMBOL_BITS, SaveCodes, Slot};
use crate::scene::LOCAL;

/// A symbol screen's *Next* button: the next symbol.
pub const NEXT: ButtonId = ButtonId(0);
/// A symbol screen's *Pause menu* button.
pub const PAUSE: ButtonId = ButtonId(1);
/// A symbol screen's *Resume* button.
pub const RESUME: ButtonId = ButtonId(2);

/// The screen of symbol `position` of a code of `length` symbols with the value
/// `value`.
pub fn symbol_screen(position: usize, length: usize, value: u8) -> TextScreen {
    let heading = format!("Code symbol {} of {length}", position + 1);
    let symbol = char::from(ALPHABET[usize::from(value)]).to_string();
    let mut items = vec!["Next", "Pause menu", "Resume"];
    if position + 1 == length {
        items.remove(0);
    }
    TextScreen::with_large(&heading, &symbol, &items)
}

/// The values symbol `index` of `codes` can take: those within the bits its fields
/// use.
pub fn symbol_values(codes: &SaveCodes, index: usize) -> Vec<u8> {
    let bits = codes.symbol_bits(index);
    (0..32).filter(|v| v & !bits == 0).collect()
}

/// The screens of each symbol of `codes`, as scenes of the symbol's ID, with their
/// stills: for each symbol in turn, one per value it can take, in value order.
pub fn symbol_screens(codes: &SaveCodes) -> Vec<Vec<(Scene, ScreenStill)>> {
    let length = codes.len();
    let mut out = Vec::new();
    for position in 0..length {
        let mut screens = Vec::new();
        for value in symbol_values(codes, position) {
            let screen = symbol_screen(position, length, value);
            let mut targets = vec![Some(SceneId::PAUSE_MENU), Some(SceneId::DISPATCHER)];
            let mut ids = vec![PAUSE, RESUME];
            if position + 1 < length {
                targets.insert(0, Some(SceneId::save_code(position + 1)));
                ids.insert(0, NEXT);
            }
            let buttons = screen
                .item_rects()
                .into_iter()
                .zip(targets)
                .zip(ids)
                .map(|((rect, go_to), id): ((SourceRect, _), _)| Button {
                    id,
                    rect,
                    action: Action {
                        effects: Vec::new(),
                        go_to,
                        clips: Vec::new(),
                    },
                    hint: ButtonHint::Other,
                    when: None,
                })
                .collect();
            let scene = Scene {
                id: SceneId::save_code(position),
                still: screen.still(),
                variants: Vec::new(),
                on_enter: Vec::new(),
                buttons,
                source_size: SCREEN_SIZE,
                clips: Vec::new(),
                motion: None,
                cue: None,
                sound: None,
            };
            let still = ScreenStill {
                still: scene.still,
                screen: screen.into(),
            };
            screens.push((scene, still));
        }
        out.push(screens);
    }
    out
}

/// What a symbol screen runs before it is shown: the scratch and save-code registers
/// back to 0.
pub fn screen_pre() -> Vec<Command> {
    [ProgramRegister::Scratch, ProgramRegister::SaveCode]
        .map(|r| Command::Set(Set::constant(r.gprm(), SetOp::Mov, 0)))
        .to_vec()
}

/// The scene of symbol `position`, as its chain sees it: no still and no buttons.
pub fn chain_scene(position: usize) -> Scene {
    Scene {
        id: SceneId::save_code(position),
        still: ld_ir::MediaRef {
            hash: ld_ir::ContentHash([0; 32]),
            kind: ld_ir::MediaKind::Still,
        },
        variants: Vec::new(),
        on_enter: Vec::new(),
        buttons: Vec::new(),
        source_size: SCREEN_SIZE,
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    }
}

/// Works out the save code's symbols from the state registers.
pub struct Symbols<'a> {
    /// The disc.
    pub disc: &'a Disc,
    /// Its checkpoints.
    pub checkpoints: &'a Checkpoints,
    /// Its codes.
    pub codes: &'a SaveCodes,
    /// Where its variables are.
    pub allocation: &'a Allocation,
}

impl Symbols<'_> {
    /// The commands of the chain of symbol `position`: the symbol into `g2`, then a
    /// jump to the screen of its value, the symbol's scene's menus counted from 1 in
    /// the order of [`symbol_values`].
    pub fn chain(&self, position: usize) -> Vec<Command> {
        let save = ProgramRegister::SaveCode.gprm();
        let payload = self.codes.payload_symbols();
        let mut out = Vec::new();
        let mut first = true;
        let symbols: Vec<(usize, u16)> = if position < payload {
            vec![(position, 1)]
        } else {
            self.codes.weights().into_iter().enumerate().collect()
        };
        for (index, weight) in symbols {
            for slot in self.codes.slots() {
                let Some(piece) = self.piece(slot, index) else {
                    continue;
                };
                out.extend(piece);
                let scratch = ProgramRegister::Scratch.gprm();
                if weight > 1 {
                    out.push(Command::Set(Set::constant(scratch, SetOp::Mul, weight)));
                }
                let op = if first { SetOp::Mov } else { SetOp::Add };
                first = false;
                out.push(Command::Set(Set {
                    gprm: save,
                    op,
                    operand: crate::registers::Operand::Gprm(scratch),
                }));
            }
        }
        if first {
            out.push(Command::Set(Set::constant(save, SetOp::Mov, 0)));
        } else if position == payload {
            out.push(Command::Set(Set::constant(save, SetOp::Mod, 32)));
        }
        let values = symbol_values(self.codes, position);
        let last = values.len() - 1;
        for (i, value) in values.into_iter().enumerate() {
            if i < last {
                out.push(Command::If {
                    test: Test {
                        gprm: save,
                        compare: Comparison::Eq,
                        value: u16::from(value),
                    },
                    then: 1,
                });
            }
            out.push(Command::JumpMenu(MenuRef {
                titleset: LOCAL,
                menu: u32::try_from(i + 1).expect("at most 32 values"),
            }));
        }
        out
    }

    /// The commands that put into `g1` the bits of the field `slot` that lie in
    /// payload symbol `index`, where they are in the symbol; none if no bit of the
    /// field is there.
    fn piece(&self, slot: &Slot, index: usize) -> Option<Vec<Command>> {
        let (word, shift) = self.codes.symbol_position(index);
        if slot.word != word {
            return None;
        }
        // The field's bits in the word, and the symbol's, from the first to the last
        // (not included).
        let (start, end) = (u32::from(slot.shift), u32::from(slot.shift + slot.width));
        let (bottom, top) = (u32::from(shift), u32::from(shift) + u32::from(SYMBOL_BITS));
        if bottom >= end || top <= start {
            return None;
        }
        // The field's bits from `a` to `b` (not included) are in the symbol.
        let a = bottom.saturating_sub(start);
        let b = top.min(end) - start;
        let scratch = ProgramRegister::Scratch.gprm();
        let set = |op, value| Command::Set(Set::constant(scratch, op, value));
        let bits = |from: u32| ((1u32 << (b - a)) - 1) << from;
        let mut out = Vec::new();
        // Where bit `a` of the field is in `g1` once read, and whether `g1` may hold
        // other bits.
        let (at, others) = match slot.item {
            Item::Variable { variable, low } => {
                let field = self.allocation.field(variable)?;
                out.push(Command::Set(Set {
                    gprm: scratch,
                    op: SetOp::Mov,
                    operand: crate::registers::Operand::Gprm(field.gprm),
                }));
                let at = u32::from(field.offset) + u32::from(low) + a;
                let mask = bits(at);
                let used = u32::from(self.allocation.used_bits(field.gprm));
                (at, used & !mask != 0)
            }
            Item::Scene => {
                out.extend(self.checkpoint_number());
                (a, a > 0 || b < u32::from(slot.width))
            }
        };
        if others {
            out.push(set(
                SetOp::And,
                u16::try_from(bits(at)).expect("bits of a register"),
            ));
        }
        // Bit `a` of the field goes to this bit of the symbol.
        let to = start + a - bottom;
        if at > to {
            out.push(set(SetOp::Div, 1 << (at - to)));
        } else if at < to {
            out.push(set(SetOp::Mul, 1 << (to - at)));
        }
        Some(out)
    }

    /// The commands that put into `g1` the number of the checkpoint a code shown in the
    /// scene of `g0` names.
    fn checkpoint_number(&self) -> Vec<Command> {
        let scratch = ProgramRegister::Scratch.gprm();
        let number = |scene: SceneId| {
            let named = self.checkpoints.named_in(scene);
            let n = self.codes.scenes().iter().position(|&s| s == named);
            u16::try_from(n.expect("a checkpoint")).expect("few checkpoints")
        };
        let mut out = Vec::new();
        let mut current = None;
        for (scene, n) in self.disc.scenes.iter().zip(1u16..) {
            let k = number(scene.id);
            if current == Some(k) {
                continue;
            }
            let set = Command::Set(Set::constant(scratch, SetOp::Mov, k));
            if current.is_some() {
                out.push(Command::If {
                    test: Test {
                        gprm: ProgramRegister::Scene.gprm(),
                        compare: Comparison::Ge,
                        value: n,
                    },
                    then: 1,
                });
            }
            out.push(set);
            current = Some(k);
        }
        out
    }
}

#[cfg(test)]
mod tests;
