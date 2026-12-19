//! Entering a save code: the keypad the title menu's *Enter code* shows, and the
//! commands that check the code typed and load it.
//!
//! # The keypad
//!
//! The keypad is a scene of the disc's own for each number of symbols typed, from none
//! to the whole code ([`SceneId::keypad`]): one still each, "Enter code" over a row of
//! dots of which that many are filled, a grid of the 32 symbols, eight to a row, and
//! *Delete* and *OK* under it, 34 buttons ([`KeypadScreen`]). The symbol `2` is
//! selected on entry and the arrow keys move through the grid.
//!
//! Each symbol's word of the code ([`SaveCodes`]) is accumulated in a register of its
//! own, `g2` ([`ProgramRegister::SaveCode`]) for the first and `g3`
//! ([`ProgramRegister::SaveCodeRest`]) for the second, so codes have at most
//! [`MAX_SYMBOLS`] symbols. A symbol button puts its value `v` in its word as `word =
//! word × 32 + v` (`mov`, for the word's first symbol) and goes to the next keypad;
//! *Delete* takes the last symbol off its word with `word = word / 32` and goes back
//! one; *OK* goes to the code's check once the code is whole, and to the "code not
//! recognised" screen before. A word never passes 15 bits, and nothing reads a word
//! before its first symbol writes it.
//!
//! # Loading
//!
//! The loader ([`SceneId::LOAD_CODE`]) is a chain of commands. It refuses, by a jump to
//! the "code not recognised" screen, exactly the codes [`SaveCodes::decode`] refuses,
//! before it changes any register of the game, so that play left for the title menu
//! can still be resumed:
//!
//! - **The check symbol.** The last word's check symbol `c` goes to its top, above the
//!   rest of the word moved down by five bits (`H`, at most ten bits): `c × 1024 + H`.
//!   For each payload symbol `pᵢ`, `g1` takes `(32 − wᵢ) · pᵢ mod 32` (`wᵢ` its weight)
//!   times 1024, and adds it to the top of the last word, taking 32 off the top when
//!   it reaches 32; the top is then `(c − Σ wᵢ·pᵢ) mod 32`, 0 exactly when the check
//!   symbol is right. Taking a symbol out of a word is a division by a power of two and
//!   a remainder by 32. No step passes `0xffff`.
//! - **Unused bits**, each word's, are 0: a compare with the lowest unused bit when
//!   they are the word's top bits, otherwise an `and` and a compare.
//! - **Ranges.** Each field that can hold a value its variable's range does not have,
//!   or a checkpoint number past the last, is compared with the first such value.
//!   Restore rules only ever give values within the range, so the ranges are checked
//!   on the code alone.
//!
//! Then it loads the code as `ld_ir::Checkpoints` says: every register of the game
//! state takes its value at the start of play, as *New game* does; each kept field is
//! unpacked from its word into `g1` (a division, a mask where other fields lie above
//! it, and a multiplication for bits kept from above bit 0) and written to its
//! variable; each restore rule runs, its condition and effect compiled as a button's;
//! the code's registers go back to 0; and play enters the checkpoint scene, chosen by a
//! compare on its number in the code, with its `local` variables reset first, so its
//! `on_enter` effects run.

use ld_ir::{
    Action, Button, ButtonHint, ButtonId, Comparison, Disc, Life, Scene, SceneId, SourceRect,
};
use std::collections::BTreeMap;

use ld_media::{KEYPAD_COLUMNS, KeypadScreen, SCREEN_SIZE, TextScreen};

use crate::adjacency::{Links, SceneOverrides};
use crate::code::Code;
use crate::program::{Command, CompileError, MenuRef, Test};
use crate::registers::{Allocation, Operand, ProgramRegister, Set, SetOp};
use crate::remote::ScreenStill;
use crate::savecode::{ALPHABET, Item, SYMBOL_BITS, SYMBOLS_PER_WORD, SaveCodes, Slot};
use crate::scene::{ENTER, SceneMenus, local};

/// A keypad's *Delete* button.
pub const DELETE: ButtonId = ButtonId(32);
/// A keypad's *OK* button.
pub const OK: ButtonId = ButtonId(33);
/// The "code not recognised" screen's *Try again* button: the keypad, empty.
pub const TRY_AGAIN: ButtonId = ButtonId(0);
/// The "code not recognised" screen's *Title menu* button.
pub const TITLE_MENU: ButtonId = ButtonId(1);

/// The registers that accumulate a code's words, first word first.
pub const ACCUMULATORS: [ProgramRegister; 2] =
    [ProgramRegister::SaveCode, ProgramRegister::SaveCodeRest];
/// The most symbols a code can have to be entered: a word in each accumulator.
pub const MAX_SYMBOLS: usize = ACCUMULATORS.len() * SYMBOLS_PER_WORD;

/// The values the keypads leave in [`ACCUMULATORS`] once the symbols `typed`, at
/// most [`MAX_SYMBOLS`], are typed, first word first: each word the symbols typed into
/// it, the first the most significant; a word no symbol is typed into yet is 0 (the
/// register keeps whatever it held).
pub fn typed_words(typed: &[u8]) -> [u16; ACCUMULATORS.len()] {
    let mut words = [0u16; ACCUMULATORS.len()];
    for (i, &v) in typed.iter().enumerate() {
        let word = &mut words[i / SYMBOLS_PER_WORD];
        *word = *word * 32 + u16::from(v);
    }
    words
}

/// The keypad button of the symbol with value `value`: its value is its ID.
pub fn symbol_button(value: u8) -> ButtonId {
    ButtonId(u32::from(value))
}

/// The keypad of a code of `length` symbols with `typed` typed.
pub fn keypad_screen(typed: usize, length: usize) -> KeypadScreen {
    let keys: Vec<String> = ALPHABET
        .iter()
        .map(|&c| char::from(c).to_string())
        .collect();
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    KeypadScreen::new("Enter code", length, typed, &keys, &["Delete", "OK"])
}

/// The screen shown for a code that is not one.
pub fn rejected_screen() -> TextScreen {
    TextScreen::new("Code not recognised", &["Try again", "Title menu"])
}

/// A scene of a screen of the disc's own: `rects` and `targets` the buttons', in ID
/// order from 0.
fn screen_scene(id: SceneId, still: ScreenStill, targets: Vec<Option<SceneId>>) -> Scene {
    let rects: Vec<SourceRect> = still.screen.button_rects();
    let buttons = rects
        .into_iter()
        .zip(targets)
        .zip(0..)
        .map(|((rect, go_to), n)| Button {
            id: ButtonId(n),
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
    Scene {
        id,
        still: still.still,
        variants: Vec::new(),
        on_enter: Vec::new(),
        buttons,
        source_size: SCREEN_SIZE,
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    }
}

/// The keypads of `codes`, from none typed to the whole code, as scenes with their
/// stills. Their buttons' moves are set here; the register commands of each are
/// [`keypad_commands`].
pub fn keypad_scenes(codes: &SaveCodes) -> Vec<(Scene, ScreenStill)> {
    let length = codes.len();
    (0..=length)
        .map(|typed| {
            let screen = keypad_screen(typed, length);
            let still = ScreenStill {
                still: screen.still(),
                screen: screen.into(),
            };
            let mut targets: Vec<Option<SceneId>> = (0..ALPHABET.len())
                .map(|_| (typed < length).then(|| SceneId::keypad(typed + 1)))
                .collect();
            targets.push(typed.checked_sub(1).map(SceneId::keypad));
            targets.push(Some(if typed == length {
                SceneId::LOAD_CODE
            } else {
                SceneId::CODE_NOT_RECOGNISED
            }));
            (
                screen_scene(SceneId::keypad(typed), still.clone(), targets),
                still,
            )
        })
        .collect()
}

/// The "code not recognised" screen, as a scene with its still.
pub fn rejected_scene() -> (Scene, ScreenStill) {
    let screen = rejected_screen();
    let still = ScreenStill {
        still: screen.still(),
        screen: screen.into(),
    };
    let targets = vec![Some(SceneId::keypad(0)), Some(SceneId::TITLE_MENU)];
    (
        screen_scene(SceneId::CODE_NOT_RECOGNISED, still.clone(), targets),
        still,
    )
}

/// The register of the word symbol `index` of a code is in.
fn accumulator(index: usize) -> u8 {
    ACCUMULATORS[index / SYMBOLS_PER_WORD].gprm()
}

/// The commands the keypad button `button` runs with `typed` symbols of a code of
/// `length` typed, before its move: a symbol goes into its word, *Delete* takes the
/// last one off.
pub fn keypad_commands(typed: usize, length: usize, button: ButtonId) -> Vec<Command> {
    let set = |gprm, op, value| Command::Set(Set::constant(gprm, op, value));
    if button.0 < ALPHABET.len() as u32 && typed < length {
        let word = accumulator(typed);
        let value = u16::try_from(button.0).expect("a symbol's value");
        if typed.is_multiple_of(SYMBOLS_PER_WORD) {
            vec![set(word, SetOp::Mov, value)]
        } else {
            let mut out = vec![set(word, SetOp::Mul, 32)];
            if value > 0 {
                out.push(set(word, SetOp::Add, value));
            }
            out
        }
    } else if button == DELETE && typed > 0 {
        vec![set(accumulator(typed - 1), SetOp::Div, 32)]
    } else {
        Vec::new()
    }
}

/// The arrow keys of a keypad where the layout of the buttons' rectangles alone would
/// not make a grid: down from the last row of symbols to *Delete* under the left half
/// and *OK* under the right, up from each to the first column of its half, and across
/// between the two.
pub fn keypad_overrides() -> SceneOverrides {
    let columns = KEYPAD_COLUMNS as u32;
    let last_row = ALPHABET.len() as u32 - columns;
    let mut links: BTreeMap<ButtonId, Links> = (0..columns)
        .map(|c| {
            let below = if c < columns / 2 { DELETE } else { OK };
            let links = Links {
                down: Some(below),
                ..Links::default()
            };
            (ButtonId(last_row + c), links)
        })
        .collect();
    links.insert(
        DELETE,
        Links {
            up: Some(ButtonId(last_row)),
            right: Some(OK),
            ..Links::default()
        },
    );
    links.insert(
        OK,
        Links {
            up: Some(ButtonId(last_row + columns / 2)),
            left: Some(DELETE),
            ..Links::default()
        },
    );
    SceneOverrides {
        default: Some(symbol_button(0)),
        links,
    }
}

/// The scene the loader's chains belong to: no still and no buttons.
pub fn loader_scene() -> Scene {
    Scene {
        id: SceneId::LOAD_CODE,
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

const SCRATCH: u8 = ProgramRegister::Scratch.gprm();

fn set(gprm: u8, op: SetOp, value: u16) -> Command {
    Command::Set(Set::constant(gprm, op, value))
}

fn copy(into: u8, from: u8) -> Command {
    Command::Set(Set {
        gprm: into,
        op: SetOp::Mov,
        operand: Operand::Gprm(from),
    })
}

fn test(gprm: u8, compare: Comparison, value: u16, then: u16) -> Command {
    Command::If {
        test: Test {
            gprm,
            compare,
            value,
        },
        then,
    }
}

/// A jump to the entry of scene `scene`.
fn enter(scene: SceneId) -> Command {
    Command::JumpMenu(MenuRef {
        titleset: ENTER,
        menu: scene.0,
    })
}

/// The commands that refuse the code when `gprm compare value`.
fn refuse_if(gprm: u8, compare: Comparison, value: u16) -> [Command; 2] {
    [
        test(gprm, compare, value, 1),
        enter(SceneId::CODE_NOT_RECOGNISED),
    ]
}

/// Works out the commands that check an entered code and load it.
pub struct Loader<'a> {
    /// The disc.
    pub disc: &'a Disc,
    /// Its codes.
    pub codes: &'a SaveCodes,
    /// Where its variables are.
    pub allocation: &'a Allocation,
    /// Its state's commands.
    pub code: Code<'a>,
}

impl Loader<'_> {
    /// The last word.
    fn last(&self) -> usize {
        self.codes.words() - 1
    }

    /// The bits of word `word` once the check symbol is out of the last word.
    fn word_bits(&self, word: usize) -> u8 {
        let symbols = (self.codes.len() - word * SYMBOLS_PER_WORD).min(SYMBOLS_PER_WORD);
        let bits = SYMBOL_BITS * symbols as u8;
        if word == self.last() {
            bits - SYMBOL_BITS
        } else {
            bits
        }
    }

    /// Where bit `shift` of word `word` is once the check symbol is out of the last
    /// word.
    fn place(&self, word: usize, shift: u8) -> u8 {
        if word == self.last() {
            shift - SYMBOL_BITS
        } else {
            shift
        }
    }

    /// The bits of word `word` the fields use, where they are once the check symbol is
    /// out of the last word.
    fn used(&self, word: usize) -> u16 {
        self.codes
            .slots()
            .iter()
            .filter(|s| s.word == word)
            .fold(0, |bits, s| {
                bits | ((1 << s.width) - 1) << self.place(word, s.shift)
            })
    }

    /// Where `slot` is: its register and its lowest bit there, and whether other
    /// fields lie above it in the register.
    fn at(&self, slot: &Slot) -> (u8, u8, bool) {
        let shift = self.place(slot.word, slot.shift);
        let above = self.used(slot.word) >> (shift + slot.width);
        (ACCUMULATORS[slot.word].gprm(), shift, above != 0)
    }

    /// The commands that put the value of `slot`'s bits into `g1`, from bit 0.
    fn unpack(&self, slot: &Slot) -> Vec<Command> {
        let (gprm, shift, above) = self.at(slot);
        let mut out = vec![copy(SCRATCH, gprm)];
        if shift > 0 {
            out.push(set(SCRATCH, SetOp::Div, 1 << shift));
        }
        if above {
            out.push(set(SCRATCH, SetOp::And, (1 << slot.width) - 1));
        }
        out
    }

    /// The commands that refuse a code whose check symbol is wrong, leaving the last
    /// word without it.
    fn check_symbol(&self) -> Vec<Command> {
        let last = ACCUMULATORS[self.last()].gprm();
        let top = 1 << (SYMBOLS_PER_WORD as u8 * SYMBOL_BITS - SYMBOL_BITS);
        let mut out = vec![
            copy(SCRATCH, last),
            set(SCRATCH, SetOp::Mod, 32),
            set(last, SetOp::Div, 32),
            set(SCRATCH, SetOp::Mul, top),
            Command::Set(Set {
                gprm: last,
                op: SetOp::Add,
                operand: Operand::Gprm(SCRATCH),
            }),
        ];
        let full = u16::try_from(usize::from(top) * 32).expect("15 bits");
        for (i, weight) in self.codes.weights().into_iter().enumerate() {
            let (word, shift) = self.codes.symbol_position(i);
            let shift = self.place(word, shift);
            out.push(copy(SCRATCH, ACCUMULATORS[word].gprm()));
            if shift > 0 {
                out.push(set(SCRATCH, SetOp::Div, 1 << shift));
            }
            // A symbol at the top of a word other than the last has nothing above.
            if word == self.last() || shift + SYMBOL_BITS < self.word_bits(word) {
                out.push(set(SCRATCH, SetOp::Mod, 32));
            }
            let factor = (32 - weight % 32) % 32;
            if factor != 1 {
                out.push(set(SCRATCH, SetOp::Mul, factor));
                out.push(set(SCRATCH, SetOp::Mod, 32));
            }
            out.push(set(SCRATCH, SetOp::Mul, top));
            out.push(Command::Set(Set {
                gprm: last,
                op: SetOp::Add,
                operand: Operand::Gprm(SCRATCH),
            }));
            out.push(test(last, Comparison::Ge, full, 1));
            out.push(set(last, SetOp::Sub, full));
        }
        out.extend(refuse_if(last, Comparison::Ge, top));
        out
    }

    /// The commands that refuse a code with a bit set that no field uses.
    fn unused_bits(&self) -> Vec<Command> {
        let mut out = Vec::new();
        for (word, register) in ACCUMULATORS.iter().enumerate().take(self.codes.words()) {
            let gprm = register.gprm();
            let all = ((1u32 << self.word_bits(word)) - 1) as u16;
            let used = self.used(word);
            let unused = all & !used;
            if unused == 0 {
                continue;
            }
            let lowest_top = 16 - used.leading_zeros();
            let top = all & !(((1u32 << lowest_top) - 1) as u16);
            if unused == top {
                out.extend(refuse_if(gprm, Comparison::Ge, 1 << lowest_top));
            } else {
                out.push(copy(SCRATCH, gprm));
                out.push(set(SCRATCH, SetOp::And, unused));
                out.extend(refuse_if(SCRATCH, Comparison::Ne, 0));
            }
        }
        out
    }

    /// The first value of `slot`'s bits a code may not hold: past its variable's range
    /// or the last checkpoint.
    fn limit(&self, slot: &Slot) -> u32 {
        match slot.item {
            Item::Scene => self.codes.scenes().len() as u32,
            Item::Variable { variable, low } => {
                let values = self
                    .disc
                    .variable(variable)
                    .expect("a valid disc has every variable")
                    .values;
                u32::from(values).div_ceil(1 << low)
            }
        }
    }

    /// The commands that refuse a code with a field out of its range.
    fn ranges(&self) -> Vec<Command> {
        let mut out = Vec::new();
        for slot in self.codes.slots() {
            let limit = self.limit(slot);
            if limit >= 1 << slot.width {
                continue;
            }
            let (gprm, shift, above) = self.at(slot);
            let first = u16::try_from(limit << shift).expect("within a word");
            if above {
                out.push(copy(SCRATCH, gprm));
                out.push(set(SCRATCH, SetOp::And, ((1 << slot.width) - 1) << shift));
                out.extend(refuse_if(SCRATCH, Comparison::Ge, first));
            } else {
                out.extend(refuse_if(gprm, Comparison::Ge, first));
            }
        }
        out
    }

    /// The commands that give the game state its values at the start of play and then
    /// the code's.
    fn unpack_fields(&self) -> Vec<Command> {
        let mut out: Vec<Command> = self
            .allocation
            .state_gprms()
            .iter()
            .map(|g| set(g, SetOp::Mov, self.allocation.initial[usize::from(g)]))
            .collect();
        for slot in self.codes.slots() {
            let Item::Variable { variable, low } = slot.item else {
                continue;
            };
            out.extend(self.unpack(slot));
            if low > 0 {
                out.push(set(SCRATCH, SetOp::Mul, 1 << low));
            }
            let field = self
                .allocation
                .field(variable)
                .expect("the allocation has every variable");
            out.extend(field.write(SCRATCH).into_iter().map(Command::Set));
        }
        out
    }

    /// The commands that enter the checkpoint scene the code names, with the code's
    /// registers back to 0.
    fn enter_checkpoint(&self) -> Vec<Command> {
        let scenes = self.codes.scenes();
        let mut out = Vec::new();
        let slot = self.codes.slots().iter().find(|s| s.item == Item::Scene);
        if let Some(slot) = slot {
            out.extend(self.unpack(slot));
        }
        for register in &ACCUMULATORS[..self.codes.words()] {
            out.push(set(register.gprm(), SetOp::Mov, 0));
        }
        for (number, &scene) in scenes.iter().enumerate() {
            let mut body: Vec<Command> = Vec::new();
            for v in &self.disc.variables {
                if let Life::Local(list) = &v.life
                    && list.contains(&scene)
                {
                    body.extend(self.code.reset(v.id));
                }
            }
            body.push(enter(scene));
            if number + 1 < scenes.len() {
                let then = u16::try_from(body.len()).expect("a short block");
                let value = u16::try_from(number).expect("few checkpoints");
                out.push(test(SCRATCH, Comparison::Eq, value, then));
            }
            out.extend(body);
        }
        out
    }

    /// Adds the loader's chains to `menus` and returns the first, counted from 1
    /// among its menus.
    pub fn build(&self, menus: &mut SceneMenus<'_>) -> Result<usize, CompileError> {
        let restore = &self
            .disc
            .checkpoints
            .as_ref()
            .expect("a disc with save codes has checkpoints")
            .restore;
        let mut head = self.check_symbol();
        head.extend(self.unused_bits());
        head.extend(self.ranges());
        head.extend(self.unpack_fields());
        let tail = self.enter_checkpoint();
        if restore.is_empty() {
            head.extend(tail);
            return menus.chain(head);
        }
        // Each rule in a chain of its own, after the next is placed: its effect, when
        // its condition holds, and on to the next either way.
        let mut next = menus.chain(tail)?;
        for rule in restore.iter().rev() {
            let mut body = self.code.effects(std::slice::from_ref(&rule.effect))?;
            body.push(local(next));
            let mut part = self
                .code
                .when(&rule.when, body, &mut |long| Ok(local(menus.chain(long)?)))?;
            part.push(local(next));
            next = menus.chain(part)?;
        }
        head.push(local(next));
        menus.chain(head)
    }
}

#[cfg(test)]
mod tests;
