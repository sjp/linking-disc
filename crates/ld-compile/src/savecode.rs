//! Save codes: the one place a checkpoint becomes a code and a code a checkpoint.
//!
//! A code is a run of symbols from a 32-symbol [`ALPHABET`] (`2`–`9` and `A`–`Z`
//! without `I` and `O`), 5 bits each: the payload symbols, then one check symbol. The
//! payload holds the bits of the disc's progress variables that its [`Checkpoints`]
//! keep, and the number of the checkpoint scene (no bits when there is only one).
//!
//! # Layout
//!
//! The symbols are grouped in threes from the first, the last group holding what is
//! left; each group is a *word*, the number its symbols make in base 32, first symbol
//! highest, so that a DVD player accumulates a word as `word × 32 + symbol` without
//! going past 15 bits. The check symbol is the lowest 5 bits of the last word. Each
//! kept field ([`Slot`]) lies in one word, never across two, so the player unpacks it
//! with one division and one remainder: the fields are placed widest first, the first
//! word with room taking each, from the word's lowest free payload bit up. The payload
//! has as few symbols as the bits need, one more each time the fields do not fit the
//! words. Bits no field uses are 0.
//!
//! # Check symbol
//!
//! With payload symbols `p₀ … pₘ₋₁` (as numbers 0–31), the check symbol is
//! `Σ wᵢ·pᵢ mod 32` with the odd weights `wᵢ = 2(m − 1 − i) + 1`: 1 for the last
//! payload symbol, 3 for the one before, and so on. Every weight is odd, so changing
//! any one symbol, the check symbol included, is always caught. Neighbouring weights
//! differ by 2, and the check symbol counts with weight −1 against the last payload
//! symbol's 1, so swapping two neighbouring symbols is caught unless they are 16 apart
//! in the alphabet (`2` and `J`, `3` and `K`, …), which no weighted sum mod 32 can
//! avoid while also catching every single change.
//!
//! # Validity
//!
//! A code is accepted when its check symbol is right, every bit no field uses is 0, the
//! scene number names a checkpoint, and every progress variable, after the restore
//! rules, is within its range. A DVD player that loads codes must refuse exactly these.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use ld_ir::{Checkpoints, Disc, Kept, Life, Restore, SceneId, Variable, VariableId, bits_for};
use thiserror::Error;

/// The symbols, in the order of their values 0 to 31.
pub const ALPHABET: [u8; 32] = *b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
/// The bits one symbol holds.
pub const SYMBOL_BITS: u8 = 5;
/// The symbols one word holds.
pub const SYMBOLS_PER_WORD: usize = 3;
/// The bits one word can hold.
const WORD_BITS: u8 = SYMBOL_BITS * SYMBOLS_PER_WORD as u8;
/// The symbols one display group holds; groups are joined by `-`.
pub const GROUP: usize = SYMBOLS_PER_WORD;

/// What a [`Slot`] holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    /// Bits of a progress variable, from bit `low` of its value.
    Variable {
        /// The variable.
        variable: VariableId,
        /// The variable's lowest bit kept.
        low: u8,
    },
    /// The number of the checkpoint scene, in [`Checkpoints::scenes`] order from 0.
    Scene,
}

/// Where a kept field is in a code: `width` bits of word `word`, from bit `shift`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Slot {
    /// What the bits hold.
    pub item: Item,
    /// The number of bits.
    pub width: u8,
    /// The word, counted from 0.
    pub word: usize,
    /// The field's lowest bit in the word.
    pub shift: u8,
}

impl Slot {
    /// The field's value in `word`.
    fn value(&self, word: u16) -> u16 {
        (word >> self.shift) & ((1 << self.width) - 1)
    }

    /// The field's bits in its word.
    fn mask(&self) -> u16 {
        ((1 << self.width) - 1) << self.shift
    }
}

/// A code: its symbols' values, 0 to 31, the check symbol last.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Code(pub Vec<u8>);

impl fmt::Display for Code {
    /// The symbols in groups of [`GROUP`], joined by `-`: `K7Q-XMB`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, &symbol) in self.0.iter().enumerate() {
            if i > 0 && i % GROUP == 0 {
                f.write_str("-")?;
            }
            let c = ALPHABET.get(usize::from(symbol)).copied().unwrap_or(b'?');
            write!(f, "{}", char::from(c))?;
        }
        Ok(())
    }
}

impl FromStr for Code {
    type Err = DecodeError;

    /// Reads a code as written: upper or lower case, with or without the `-` between
    /// groups and spaces.
    fn from_str(text: &str) -> Result<Self, DecodeError> {
        text.chars()
            .filter(|c| *c != '-' && !c.is_whitespace())
            .map(|c| {
                let upper = c.to_ascii_uppercase();
                ALPHABET
                    .iter()
                    .position(|&a| char::from(a) == upper)
                    .map(|v| v as u8)
                    .ok_or(DecodeError::NotASymbol(c))
            })
            .collect::<Result<Vec<u8>, _>>()
            .map(Code)
    }
}

/// A checkpoint: the scene play is put in and every variable's value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    /// The checkpoint scene.
    pub scene: SceneId,
    /// The value of every variable of the disc.
    pub values: BTreeMap<VariableId, u16>,
}

/// Why a disc's checkpoints cannot be made into codes.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum LayoutError {
    /// A field is wider than a word.
    #[error("the save code keeps {width} bits of {item:?}, more than a word's {WORD_BITS}")]
    TooWide {
        /// The field.
        item: Item,
        /// Its width.
        width: u8,
    },
}

/// Why a state has no code.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum EncodeError {
    /// The scene is not a checkpoint.
    #[error("{0} is not a checkpoint")]
    NotACheckpoint(SceneId),
    /// A progress variable has no value, or one outside its range.
    #[error("{variable} has no value in its range ({value:?})")]
    BadValue {
        /// The variable.
        variable: VariableId,
        /// Its value, if given.
        value: Option<u16>,
    },
    /// Loading the code would not give back a progress variable's value: bits the code
    /// does not keep are not what the restore rules give.
    #[error("{variable} is {value}, but a code would give back {restored}")]
    NotRestored {
        /// The variable.
        variable: VariableId,
        /// Its value.
        value: u16,
        /// The value loading the code gives.
        restored: u16,
    },
}

/// Why a code is refused.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum DecodeError {
    /// A character is not a symbol.
    #[error("{0:?} is not a symbol of a save code")]
    NotASymbol(char),
    /// The code has the wrong number of symbols.
    #[error("a save code has {expected} symbols, not {found}")]
    Length {
        /// The code's length.
        expected: usize,
        /// The symbols given.
        found: usize,
    },
    /// The check symbol is wrong.
    #[error("the check symbol is wrong")]
    Check,
    /// A bit that no field uses is set.
    #[error("a bit no field uses is set")]
    Padding,
    /// The scene number names no checkpoint.
    #[error("checkpoint {0} does not exist")]
    Scene(u16),
    /// A progress variable is outside its range.
    #[error("{variable} would be {value}, outside its range")]
    OutOfRange {
        /// The variable.
        variable: VariableId,
        /// The value.
        value: u16,
    },
}

/// The save codes of a disc: the layout its checkpoints give, with [`encode`] and
/// [`decode`].
///
/// [`encode`]: SaveCodes::encode
/// [`decode`]: SaveCodes::decode
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveCodes {
    slots: Vec<Slot>,
    payload: usize,
    scenes: Vec<SceneId>,
    variables: Vec<Variable>,
    restore: Vec<Restore>,
}

impl SaveCodes {
    /// The layout of `disc`'s codes, which must be valid; `None` if it has no
    /// checkpoints.
    pub fn new(disc: &Disc) -> Result<Option<SaveCodes>, LayoutError> {
        let Some(checkpoints) = &disc.checkpoints else {
            return Ok(None);
        };
        Self::of(&disc.variables, checkpoints).map(Some)
    }

    fn of(variables: &[Variable], checkpoints: &Checkpoints) -> Result<SaveCodes, LayoutError> {
        let mut variables = variables.to_vec();
        variables.sort_by_key(|v| v.id);
        let kept: BTreeMap<VariableId, Kept> =
            checkpoints.kept.iter().map(|k| (k.variable, *k)).collect();
        let mut fields: Vec<(Item, u8)> = variables
            .iter()
            .filter(|v| v.life == Life::Progress)
            .map(|v| match kept.get(&v.id) {
                Some(k) => (
                    Item::Variable {
                        variable: v.id,
                        low: k.low,
                    },
                    k.width,
                ),
                None => (
                    Item::Variable {
                        variable: v.id,
                        low: 0,
                    },
                    bits_for(v.values),
                ),
            })
            .collect();
        let scenes = checkpoints.scenes.len();
        if scenes > 1 {
            let top = u16::try_from(scenes).unwrap_or(u16::MAX);
            fields.push((Item::Scene, bits_for(top)));
        }
        if let Some(&(item, width)) = fields.iter().find(|(_, w)| *w > WORD_BITS) {
            return Err(LayoutError::TooWide { item, width });
        }
        // Widest first; variables in ID order, then the scene.
        fields.sort_by_key(|&(item, width)| (std::cmp::Reverse(width), item));
        let bits: usize = fields.iter().map(|(_, w)| usize::from(*w)).sum();
        let mut payload = bits.div_ceil(usize::from(SYMBOL_BITS)).max(1);
        loop {
            if let Some(slots) = place(&fields, payload) {
                return Ok(SaveCodes {
                    slots,
                    payload,
                    scenes: checkpoints.scenes.clone(),
                    variables,
                    restore: checkpoints.restore.clone(),
                });
            }
            payload += 1;
        }
    }

    /// The number of symbols of a code, the check symbol included.
    pub fn len(&self) -> usize {
        self.payload + 1
    }

    /// Always false: a code has at least a payload symbol and the check symbol.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// The number of payload symbols.
    pub fn payload_symbols(&self) -> usize {
        self.payload
    }

    /// The bits the fields use.
    pub fn payload_bits(&self) -> u32 {
        self.slots.iter().map(|s| u32::from(s.width)).sum()
    }

    /// The fields, in the order they were placed: widest first.
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// The number of words.
    pub fn words(&self) -> usize {
        self.len().div_ceil(SYMBOLS_PER_WORD)
    }

    /// The checkpoint scenes, in the order the scene field numbers them.
    pub fn scenes(&self) -> &[SceneId] {
        &self.scenes
    }

    /// The word symbol `index` of a code is in, and its lowest bit there.
    pub fn symbol_position(&self, index: usize) -> (usize, u8) {
        assert!(
            index < self.len(),
            "symbol {index} of a {}-symbol code",
            self.len()
        );
        let word = index / SYMBOLS_PER_WORD;
        let end = ((word + 1) * SYMBOLS_PER_WORD).min(self.len());
        let below = end - 1 - index;
        (word, SYMBOL_BITS * below as u8)
    }

    /// The weight of each payload symbol in the check symbol.
    pub fn weights(&self) -> Vec<u16> {
        (0..self.payload)
            .map(|i| (2 * (self.payload - 1 - i) as u16 + 1) % 32)
            .collect()
    }

    /// The check symbol of `payload`, the payload symbols.
    pub fn check_symbol(&self, payload: &[u8]) -> u8 {
        let sum: u32 = payload
            .iter()
            .zip(self.weights())
            .map(|(&p, w)| u32::from(p) * u32::from(w))
            .sum();
        (sum % 32) as u8
    }

    /// The words of a code of the right length.
    pub fn words_of(&self, code: &Code) -> Vec<u16> {
        let mut words = vec![0u16; self.words()];
        for (i, &symbol) in code.0.iter().enumerate() {
            let (word, shift) = self.symbol_position(i);
            words[word] |= u16::from(symbol) << shift;
        }
        words
    }

    /// The bits of symbol `index` that some field uses, as a number from 0 to 31: all
    /// five for the check symbol.
    pub fn symbol_bits(&self, index: usize) -> u8 {
        if index == self.payload {
            return 31;
        }
        let (word, shift) = self.symbol_position(index);
        let used = self
            .slots
            .iter()
            .filter(|s| s.word == word)
            .fold(0u16, |bits, s| bits | s.mask());
        ((used >> shift) & 31) as u8
    }

    /// The code of the checkpoint at `scene` with the progress variables' values in
    /// `values` (other variables' values are ignored).
    pub fn encode(
        &self,
        scene: SceneId,
        values: &BTreeMap<VariableId, u16>,
    ) -> Result<Code, EncodeError> {
        let code = self.spell(scene, values)?;
        let loaded = self
            .decode(&code)
            .expect("a code made from values in range decodes");
        for v in self.progress() {
            let (value, restored) = (values[&v.id], loaded.values[&v.id]);
            if value != restored {
                return Err(EncodeError::NotRestored {
                    variable: v.id,
                    value,
                    restored,
                });
            }
        }
        Ok(code)
    }

    /// The code that holds the bits of `values` that codes keep and the checkpoint at
    /// `scene`, whether or not loading it gives the values back: what a code shown in
    /// that state spells. [`encode`](Self::encode) refuses the states it does not give
    /// back.
    pub fn spell(
        &self,
        scene: SceneId,
        values: &BTreeMap<VariableId, u16>,
    ) -> Result<Code, EncodeError> {
        let number = self
            .scenes
            .iter()
            .position(|&s| s == scene)
            .ok_or(EncodeError::NotACheckpoint(scene))?;
        let mut words = vec![0u16; self.words()];
        for slot in &self.slots {
            let bits = match slot.item {
                Item::Scene => number as u16,
                Item::Variable { variable, low } => {
                    let range = self.range(variable);
                    let value = values.get(&variable).copied();
                    match value {
                        Some(v) if v < range => (v >> low) & ((1 << slot.width) - 1),
                        _ => return Err(EncodeError::BadValue { variable, value }),
                    }
                }
            };
            words[slot.word] |= bits << slot.shift;
        }
        let mut symbols: Vec<u8> = (0..self.payload)
            .map(|i| {
                let (word, shift) = self.symbol_position(i);
                ((words[word] >> shift) & 31) as u8
            })
            .collect();
        symbols.push(self.check_symbol(&symbols));
        Ok(Code(symbols))
    }

    /// The checkpoint `code` loads: its scene, and every variable as loading the code
    /// sets it (the progress variables from the code, the others at their initial
    /// values, then the restore rules).
    pub fn decode(&self, code: &Code) -> Result<Checkpoint, DecodeError> {
        if code.0.len() != self.len() {
            return Err(DecodeError::Length {
                expected: self.len(),
                found: code.0.len(),
            });
        }
        if code.0.iter().any(|&s| s >= 32) {
            return Err(DecodeError::Check);
        }
        let (payload, check) = code.0.split_at(self.payload);
        if self.check_symbol(payload) != check[0] {
            return Err(DecodeError::Check);
        }
        // The words without the check symbol.
        let mut words = self.words_of(code);
        let last = words.len() - 1;
        words[last] &= !31;
        let mut used = vec![0u16; words.len()];
        for slot in &self.slots {
            used[slot.word] |= slot.mask();
        }
        if words.iter().zip(&used).any(|(w, u)| w & !u != 0) {
            return Err(DecodeError::Padding);
        }
        let mut values: BTreeMap<VariableId, u16> =
            self.variables.iter().map(|v| (v.id, v.initial)).collect();
        for v in self.progress() {
            values.insert(v.id, 0);
        }
        let mut scene = self.scenes[0];
        for slot in &self.slots {
            let bits = slot.value(words[slot.word]);
            match slot.item {
                Item::Scene => {
                    scene = *self
                        .scenes
                        .get(usize::from(bits))
                        .ok_or(DecodeError::Scene(bits))?;
                }
                Item::Variable { variable, low } => {
                    values.insert(variable, bits << low);
                }
            }
        }
        self.check_ranges(&values)?;
        for rule in &self.restore {
            if rule.when.holds(&|v| values[&v]) {
                let variable = rule.effect.variable();
                let next = rule.effect.apply(values[&variable], self.range(variable));
                values.insert(variable, next);
            }
        }
        self.check_ranges(&values)?;
        Ok(Checkpoint { scene, values })
    }

    fn progress(&self) -> impl Iterator<Item = &Variable> {
        self.variables.iter().filter(|v| v.life == Life::Progress)
    }

    fn range(&self, variable: VariableId) -> u16 {
        self.variables
            .iter()
            .find(|v| v.id == variable)
            .map_or(0, |v| v.values)
    }

    fn check_ranges(&self, values: &BTreeMap<VariableId, u16>) -> Result<(), DecodeError> {
        for v in self.progress() {
            let value = values[&v.id];
            if value >= v.values {
                return Err(DecodeError::OutOfRange {
                    variable: v.id,
                    value,
                });
            }
        }
        Ok(())
    }
}

/// Places the fields, widest first, in the words of a code with `payload` payload
/// symbols; `None` if they do not fit.
fn place(fields: &[(Item, u8)], payload: usize) -> Option<Vec<Slot>> {
    let len = payload + 1;
    let words = len.div_ceil(SYMBOLS_PER_WORD);
    // Each word's lowest free payload bit, and its payload bits.
    let mut free: Vec<u8> = vec![0; words];
    let top: Vec<u8> = (0..words)
        .map(|w| {
            let symbols = (len - w * SYMBOLS_PER_WORD).min(SYMBOLS_PER_WORD);
            SYMBOL_BITS * symbols as u8
        })
        .collect();
    free[words - 1] = SYMBOL_BITS;
    let mut slots = Vec::with_capacity(fields.len());
    for &(item, width) in fields {
        let word = (0..words).find(|&w| free[w] + width <= top[w])?;
        slots.push(Slot {
            item,
            width,
            word,
            shift: free[word],
        });
        free[word] += width;
    }
    Some(slots)
}

#[cfg(test)]
mod tests;
