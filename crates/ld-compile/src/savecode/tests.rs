use std::collections::BTreeSet;

use ld_ir::{AtEnd, Condition, Effect};
use proptest::prelude::*;

use super::*;

fn variable(id: u32, values: u16, life: Life) -> Variable {
    Variable {
        id: VariableId(id),
        values,
        initial: 0,
        life,
    }
}

fn scenes(n: u32) -> Vec<SceneId> {
    (0..n).map(|i| SceneId(100 + i)).collect()
}

fn add_when(variable: u32, value: u16, amount: u16) -> Restore {
    Restore {
        when: Condition::equals(VariableId(variable), value),
        effect: Effect::Add {
            variable: VariableId(variable),
            amount,
            at_end: AtEnd::Clamp,
        },
    }
}

// Myst's progress, by catalogue number: the ship afloat, the gears open, the ending,
// the held page, the red and blue books, and the two ways the code keeps itself.
const SHIP: u32 = 10;
const GEARS: u32 = 40;
const ENDING: u32 = 106;
const HELD: u32 = 1000;
const RED: u32 = 1001;
const BLUE: u32 = 1002;
const SELENITIC: u32 = 1126;
const CHANNELWOOD: u32 = 1127;
const GOOD_ENDING: u16 = 4;

/// The shape of Myst's checkpoints: the books keep their five age pages, the
/// "complete" bit following from five pages and the fireplace bit from the good
/// ending; `ways` adds the two ways to the ages, `points` arrival points.
fn myst(ways: bool, points: u32) -> SaveCodes {
    let mut variables = vec![
        variable(SHIP, 2, Life::Progress),
        variable(GEARS, 2, Life::Progress),
        variable(ENDING, 5, Life::Progress),
        variable(HELD, 14, Life::Progress),
        variable(RED, 128, Life::Progress),
        variable(BLUE, 128, Life::Progress),
        variable(2000, 360, Life::Game),
        variable(2001, 10, Life::Local(vec![SceneId(100)])),
    ];
    variables[6].initial = 7;
    if ways {
        variables.push(variable(SELENITIC, 2, Life::Progress));
        variables.push(variable(CHANNELWOOD, 2, Life::Progress));
    }
    let book = |id| Kept {
        variable: VariableId(id),
        low: 0,
        width: 5,
    };
    let mut restore = Vec::new();
    for b in [RED, BLUE] {
        restore.push(add_when(b, 31, 64));
        restore.push(Restore {
            when: Condition::equals(VariableId(ENDING), GOOD_ENDING),
            effect: Effect::Add {
                variable: VariableId(b),
                amount: 32,
                at_end: AtEnd::Clamp,
            },
        });
    }
    let checkpoints = Checkpoints {
        scenes: scenes(points),
        kept: vec![book(RED), book(BLUE)],
        restore,
        regions: Vec::new(),
    };
    SaveCodes::of(&variables, &checkpoints).unwrap()
}

/// The book's value at a checkpoint with `pages` (bits 0 to 4) in it.
fn book(pages: u16, ending: u16) -> u16 {
    let complete = if pages == 31 { 64 } else { 0 };
    let fireplace = if ending == GOOD_ENDING { 32 } else { 0 };
    pages | complete | fireplace
}

/// Every code made from `code` by changing one symbol.
fn single_changes(code: &Code) -> impl Iterator<Item = Code> + '_ {
    (0..code.0.len()).flat_map(move |i| {
        (0..32u8).filter(move |&s| s != code.0[i]).map(move |s| {
            let mut changed = code.clone();
            changed.0[i] = s;
            changed
        })
    })
}

/// Checks that no single change of `code` is accepted, and that a swap of two
/// neighbouring symbols is accepted only when they are 16 apart.
fn assert_errors_caught(codes: &SaveCodes, code: &Code) {
    for changed in single_changes(code) {
        assert_eq!(codes.decode(&changed), Err(DecodeError::Check), "{changed}");
    }
    for i in 0..code.0.len() - 1 {
        let (a, b) = (code.0[i], code.0[i + 1]);
        if a == b {
            continue;
        }
        let mut swapped = code.clone();
        swapped.0.swap(i, i + 1);
        if a.abs_diff(b) != 16 {
            assert_eq!(codes.decode(&swapped), Err(DecodeError::Check), "{swapped}");
        } else {
            let sum = |c: &Code| codes.check_symbol(&c.0[..codes.payload_symbols()]);
            assert_eq!(sum(&swapped), *swapped.0.last().unwrap(), "{swapped}");
        }
    }
}

#[test]
fn the_alphabet_has_no_lookalikes() {
    let set: BTreeSet<u8> = ALPHABET.iter().copied().collect();
    assert_eq!(set.len(), 32);
    for c in *b"01IO" {
        assert!(!set.contains(&c));
    }
    assert!(
        set.iter()
            .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
    );
}

#[test]
fn codes_are_written_in_groups_and_read_back() {
    let code = Code(vec![0, 31, 8, 9, 22, 1]);
    assert_eq!(code.to_string(), "2ZA-BQ3");
    assert_eq!("2ZA-BQ3".parse::<Code>(), Ok(code.clone()));
    assert_eq!("2za bq3".parse::<Code>(), Ok(code));
    assert_eq!(Code(vec![1, 2, 3, 4]).to_string(), "345-6");
    assert_eq!("2Z0".parse::<Code>(), Err(DecodeError::NotASymbol('0')));
    assert_eq!("I".parse::<Code>(), Err(DecodeError::NotASymbol('I')));
}

#[test]
fn myst_codes_have_five_symbols_now_and_six_with_every_age() {
    // Myst Island alone: one arrival point, no ways kept apart from the ship and gears.
    let island = myst(false, 1);
    assert_eq!(island.payload_bits(), 1 + 1 + 3 + 4 + 5 + 5);
    assert_eq!(island.len(), 5);
    // Every age: the two ways and six arrival points.
    let all = myst(true, 6);
    assert_eq!(all.payload_bits(), 24);
    assert_eq!(all.len(), 6);
    assert_eq!(all.words(), 2);
    assert_eq!(all.weights(), [9, 7, 5, 3, 1]);
    // Each field lies in one word, and no two overlap.
    let mut used = [0u16; 2];
    for slot in all.slots() {
        assert!(slot.shift + slot.width <= 15);
        assert_eq!(used[slot.word] & slot.mask(), 0);
        used[slot.word] |= slot.mask();
    }
    assert_eq!(used[1] & 31, 0, "the check symbol's bits are free");
}

#[test]
fn symbols_fill_words_of_three_first_symbol_highest() {
    let codes = myst(true, 6);
    let positions: Vec<(usize, u8)> = (0..6).map(|i| codes.symbol_position(i)).collect();
    assert_eq!(
        positions,
        [(0, 10), (0, 5), (0, 0), (1, 10), (1, 5), (1, 0)]
    );
    let island = myst(false, 1);
    let positions: Vec<(usize, u8)> = (0..5).map(|i| island.symbol_position(i)).collect();
    assert_eq!(positions, [(0, 10), (0, 5), (0, 0), (1, 5), (1, 0)]);
    let code = Code(vec![1, 2, 3, 4, 5]);
    assert_eq!(
        island.words_of(&code),
        [(1 << 10) | (2 << 5) | 3, (4 << 5) | 5]
    );
}

#[test]
fn a_new_game_loads_every_variable_at_its_start() {
    let codes = myst(true, 6);
    let start: BTreeMap<VariableId, u16> = BTreeMap::new();
    let zero: BTreeMap<VariableId, u16> = codes.progress().map(|v| (v.id, 0)).collect();
    assert!(codes.encode(SceneId(100), &start).is_err());
    let code = codes.encode(SceneId(100), &zero).unwrap();
    assert_eq!(code.to_string(), "222-222");
    let loaded = codes.decode(&code).unwrap();
    assert_eq!(loaded.scene, SceneId(100));
    assert_eq!(
        loaded.values[&VariableId(2000)],
        7,
        "game state at its start"
    );
    assert_eq!(loaded.values[&VariableId(2001)], 0);
    assert_eq!(loaded.values.len(), 10);
}

#[test]
fn a_restore_rule_can_put_game_state_back() {
    // A progress flag that stands for a machine's setting, which the code does not
    // keep: loading a code with the flag set puts the machine there.
    let variables = vec![variable(1, 2, Life::Progress), variable(2, 100, Life::Game)];
    let checkpoints = Checkpoints {
        scenes: scenes(1),
        kept: Vec::new(),
        restore: vec![Restore {
            when: Condition::equals(VariableId(1), 1),
            effect: Effect::Set {
                variable: VariableId(2),
                value: 59,
            },
        }],
        regions: Vec::new(),
    };
    let codes = SaveCodes::of(&variables, &checkpoints).unwrap();
    assert_eq!(codes.payload_bits(), 1);
    for (flag, machine) in [(0, 0), (1, 59)] {
        // The machine's own value in play is not what the code keeps.
        let values = BTreeMap::from([(VariableId(1), flag), (VariableId(2), 12)]);
        let code = codes.encode(SceneId(100), &values).unwrap();
        let loaded = codes.decode(&code).unwrap();
        assert_eq!(loaded.values[&VariableId(1)], flag);
        assert_eq!(loaded.values[&VariableId(2)], machine);
    }
}

#[test]
fn bits_the_code_does_not_keep_must_be_restorable() {
    let codes = myst(false, 1);
    let mut values: BTreeMap<VariableId, u16> = codes.progress().map(|v| (v.id, 0)).collect();
    values.insert(VariableId(RED), 31);
    assert_eq!(
        codes.encode(SceneId(100), &values),
        Err(EncodeError::NotRestored {
            variable: VariableId(RED),
            value: 31,
            restored: 95,
        })
    );
    // Spelt as it is, the state loads with the bit set.
    let spelt = codes.spell(SceneId(100), &values).unwrap();
    assert_eq!(codes.decode(&spelt).unwrap().values[&VariableId(RED)], 95);
    values.insert(VariableId(RED), 95);
    assert_eq!(codes.encode(SceneId(100), &values), Ok(spelt));
    values.insert(VariableId(HELD), 14);
    assert_eq!(
        codes.encode(SceneId(100), &values),
        Err(EncodeError::BadValue {
            variable: VariableId(HELD),
            value: Some(14),
        })
    );
    values.insert(VariableId(HELD), 0);
    assert_eq!(
        codes.encode(SceneId(101), &values),
        Err(EncodeError::NotACheckpoint(SceneId(101)))
    );
}

#[test]
fn codes_with_bad_fields_are_refused() {
    let codes = myst(true, 6);
    let with_check = |mut payload: Vec<u8>| {
        let check = codes.check_symbol(&payload);
        payload.push(check);
        Code(payload)
    };
    assert_eq!(
        codes.decode(&Code(vec![0; 5])),
        Err(DecodeError::Length {
            expected: 6,
            found: 5
        })
    );
    // Every field at its highest: the held page and ending out of range, or the
    // scene, or a padding bit, whichever is checked first.
    let all_ones = with_check(vec![31; 5]);
    assert!(codes.decode(&all_ones).is_err());
    // Each slot filled with ones alone.
    for slot in codes.slots() {
        let mut words = vec![0u16; codes.words()];
        words[slot.word] = slot.mask();
        let payload: Vec<u8> = (0..5)
            .map(|i| {
                let (w, s) = codes.symbol_position(i);
                ((words[w] >> s) & 31) as u8
            })
            .collect();
        let result = codes.decode(&with_check(payload));
        match slot.item {
            Item::Scene => assert_eq!(result, Err(DecodeError::Scene(7))),
            Item::Variable { variable, .. } if variable == VariableId(ENDING) => {
                assert_eq!(result, Err(DecodeError::OutOfRange { variable, value: 7 }))
            }
            Item::Variable { variable, .. } if variable == VariableId(HELD) => {
                assert_eq!(
                    result,
                    Err(DecodeError::OutOfRange {
                        variable,
                        value: 15
                    })
                )
            }
            Item::Variable { .. } => assert!(result.is_ok(), "{slot:?}"),
        }
    }
}

/// A small layout: a three-valued variable, a flag, a variable of eight values that
/// keeps its two low bits (bit 2 set when both are), and three scenes: 7 bits, three
/// symbols. Every state and every one of the 32³ codes.
#[test]
fn every_code_of_a_small_layout() {
    let variables = vec![
        variable(1, 3, Life::Progress),
        variable(2, 2, Life::Progress),
        variable(3, 8, Life::Progress),
        variable(4, 4, Life::Game),
    ];
    let checkpoints = Checkpoints {
        scenes: scenes(3),
        kept: vec![Kept {
            variable: VariableId(3),
            low: 0,
            width: 2,
        }],
        restore: vec![add_when(3, 3, 4)],
        regions: Vec::new(),
    };
    let codes = SaveCodes::of(&variables, &checkpoints).unwrap();
    assert_eq!(codes.len(), 3);
    let mut valid = BTreeSet::new();
    for a in 0..3 {
        for b in 0..2 {
            for c in 0..4u16 {
                for &scene in &scenes(3) {
                    let c = if c == 3 { 7 } else { c };
                    let values = BTreeMap::from([
                        (VariableId(1), a),
                        (VariableId(2), b),
                        (VariableId(3), c),
                    ]);
                    let code = codes.encode(scene, &values).unwrap();
                    let loaded = codes.decode(&code).unwrap();
                    assert_eq!(loaded.scene, scene);
                    for (id, value) in &values {
                        assert_eq!(loaded.values[id], *value);
                    }
                    assert_eq!(loaded.values[&VariableId(4)], 0);
                    assert_errors_caught(&codes, &code);
                    assert!(valid.insert(code));
                }
            }
        }
    }
    assert_eq!(valid.len(), 3 * 2 * 4 * 3);
    // No other code is accepted.
    let mut accepted = 0;
    for n in 0..32u32 * 32 * 32 {
        let code = Code(vec![(n >> 10) as u8, (n >> 5 & 31) as u8, (n & 31) as u8]);
        if codes.decode(&code).is_ok() {
            assert!(valid.contains(&code), "{code}");
            accepted += 1;
        }
    }
    assert_eq!(accepted, valid.len());
}

/// A layout over two words: fields of 5, 5, 4 and 3 bits, 17 bits in four payload
/// symbols. Every state round-trips; errors are checked on a sample.
#[test]
fn every_state_of_a_two_word_layout() {
    let variables = vec![
        variable(1, 32, Life::Progress),
        variable(2, 32, Life::Progress),
        variable(3, 16, Life::Progress),
        variable(4, 8, Life::Progress),
    ];
    let checkpoints = Checkpoints {
        scenes: scenes(1),
        kept: Vec::new(),
        restore: Vec::new(),
        regions: Vec::new(),
    };
    let codes = SaveCodes::of(&variables, &checkpoints).unwrap();
    assert_eq!(codes.len(), 5);
    let mut seen = BTreeSet::new();
    for n in 0..1u32 << 17 {
        let values = BTreeMap::from([
            (VariableId(1), (n & 31) as u16),
            (VariableId(2), (n >> 5 & 31) as u16),
            (VariableId(3), (n >> 10 & 15) as u16),
            (VariableId(4), (n >> 14) as u16),
        ]);
        let code = codes.encode(SceneId(100), &values).unwrap();
        let loaded = codes.decode(&code).unwrap();
        assert_eq!(loaded.values, values);
        if n % 509 == 0 {
            assert_errors_caught(&codes, &code);
        }
        assert!(seen.insert(code));
    }
}

#[test]
fn fields_that_do_not_fit_lengthen_the_code() {
    // Three fields of 8 bits: 24 bits would need five payload symbols, but no two of
    // them fit one 15-bit word, so each takes a word of its own, and the last word
    // needs two payload symbols beside the check symbol: eight in all.
    let variables: Vec<Variable> = (1..=3).map(|i| variable(i, 256, Life::Progress)).collect();
    let checkpoints = Checkpoints {
        scenes: scenes(1),
        kept: Vec::new(),
        restore: Vec::new(),
        regions: Vec::new(),
    };
    let codes = SaveCodes::of(&variables, &checkpoints).unwrap();
    assert_eq!(codes.payload_symbols(), 8);
    let wide = [variable(1, 1 << 15 | 1, Life::Progress)];
    assert_eq!(
        SaveCodes::of(&wide, &checkpoints),
        Err(LayoutError::TooWide {
            item: Item::Variable {
                variable: VariableId(1),
                low: 0
            },
            width: 16
        })
    );
}

proptest! {
    /// Myst's whole layout: any checkpoint state comes back from its code, and no
    /// single change or neighbour swap (but those of symbols 16 apart) is accepted.
    #[test]
    fn myst_checkpoints_round_trip(
        red in 0u16..32,
        blue in 0u16..32,
        ending in prop_oneof![Just(0u16), 0u16..5],
        held in 0u16..14,
        flags in 0u16..16,
        scene in 0u32..6,
    ) {
        let codes = myst(true, 6);
        let values = BTreeMap::from([
            (VariableId(SHIP), flags & 1),
            (VariableId(GEARS), flags >> 1 & 1),
            (VariableId(SELENITIC), flags >> 2 & 1),
            (VariableId(CHANNELWOOD), flags >> 3),
            (VariableId(ENDING), ending),
            (VariableId(HELD), held),
            (VariableId(RED), book(red, ending)),
            (VariableId(BLUE), book(blue, ending)),
        ]);
        let scene = SceneId(100 + scene);
        let code = codes.encode(scene, &values).unwrap();
        let loaded = codes.decode(&code).unwrap();
        prop_assert_eq!(loaded.scene, scene);
        for (id, value) in &values {
            prop_assert_eq!(loaded.values[id], *value);
        }
        assert_errors_caught(&codes, &code);
    }
}

#[test]
fn symbol_bits_are_those_the_fields_use() {
    for (ways, points) in [(false, 1), (true, 6)] {
        let codes = myst(ways, points);
        for i in 0..codes.len() {
            let (word, shift) = codes.symbol_position(i);
            // Every field at its widest: its bits in the symbol, and nothing else.
            let mut words = vec![0u16; codes.words()];
            for slot in codes.slots() {
                words[slot.word] |= ((1 << slot.width) - 1) << slot.shift;
            }
            let expected = if i == codes.payload_symbols() {
                31
            } else {
                ((words[word] >> shift) & 31) as u8
            };
            assert_eq!(codes.symbol_bits(i), expected, "{ways} {points}: {i}");
        }
    }
    // Myst Island's 19 bits leave one of the four payload symbols' 20 unused.
    let codes = myst(false, 1);
    let unused: u32 = (0..codes.payload_symbols())
        .map(|i| 5 - codes.symbol_bits(i).count_ones())
        .sum();
    assert_eq!(unused, 1);
}
