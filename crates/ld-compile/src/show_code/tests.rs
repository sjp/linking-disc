use std::collections::BTreeMap;

use ld_ir::{
    AtEnd, Condition, ContentHash, Effect, Kept, Life, MediaKind, MediaRef, Region, Restore,
    SourceSize, Variable, VariableId,
};

use super::*;
use crate::limits::Limits;
use crate::registers::{GPRMS, allocate};

fn variable(id: u32, values: u16, life: Life) -> Variable {
    Variable {
        id: VariableId(id),
        values,
        initial: 0,
        life,
    }
}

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
            width: 640,
            height: 480,
        },
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    }
}

/// A disc of eight scenes and progress variables of many widths, one kept in part
/// from bit 1, with three checkpoints: scenes 1–3 name the checkpoint 2, 4–6 the
/// checkpoint 5, 7 itself and 8 the first, 2. `extra` adds progress variables until
/// the code takes two words.
fn disc(extra: bool) -> Disc {
    let mut variables = vec![
        variable(1, 2, Life::Progress),
        variable(2, 128, Life::Progress),
        variable(3, 14, Life::Progress),
        variable(4, 5, Life::Progress),
        variable(5, 8, Life::Progress),
        variable(6, 360, Life::Game),
        variable(7, 3, Life::Local(vec![SceneId(1)])),
    ];
    if extra {
        variables.push(variable(8, 128, Life::Progress));
        variables.push(variable(9, 2, Life::Progress));
        variables.push(variable(10, 16, Life::Progress));
    }
    let checkpoints = Checkpoints {
        scenes: vec![SceneId(2), SceneId(5), SceneId(7)],
        kept: vec![
            Kept {
                variable: VariableId(2),
                low: 0,
                width: 5,
            },
            Kept {
                variable: VariableId(5),
                low: 1,
                width: 2,
            },
        ],
        restore: vec![Restore {
            when: Condition::equals(VariableId(2), 31),
            effect: Effect::Add {
                variable: VariableId(2),
                amount: 64,
                at_end: AtEnd::Clamp,
            },
        }],
        regions: vec![
            Region {
                checkpoint: SceneId(2),
                scenes: vec![SceneId(1), SceneId(2), SceneId(3)],
            },
            Region {
                checkpoint: SceneId(5),
                scenes: vec![SceneId(4), SceneId(5), SceneId(6)],
            },
        ],
    };
    Disc {
        scenes: (1..=8).map(scene).collect(),
        entry: SceneId(1),
        variables,
        checkpoints: Some(checkpoints),
        pages: None,
        opening: Vec::new(),
    }
}

/// Runs `commands` on `gprms` until a jump: the menu of the scene it jumps to.
fn run(commands: &[Command], gprms: &mut [u16; GPRMS as usize]) -> u32 {
    let mut i = 0;
    while i < commands.len() {
        match commands[i] {
            Command::JumpMenu(to) => {
                assert_eq!(to.titleset, LOCAL);
                return to.menu;
            }
            Command::Set(set) => set.apply(gprms),
            Command::If { test, then } => {
                if !test.holds(gprms) {
                    i += usize::from(then);
                }
            }
        }
        i += 1;
    }
    panic!("the chain ends without a jump");
}

/// A run of states from a fixed seed: each progress variable's value, anywhere in its
/// range.
fn states(disc: &Disc, count: usize) -> Vec<BTreeMap<VariableId, u16>> {
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    (0..count)
        .map(|_| {
            disc.variables
                .iter()
                .map(|v| (v.id, (next() % u64::from(v.values)) as u16))
                .collect()
        })
        .collect()
}

#[test]
fn every_symbol_the_chains_show_is_the_codec_s() {
    for extra in [false, true] {
        let disc = disc(extra);
        let checkpoints = disc.checkpoints.as_ref().unwrap();
        let codes = SaveCodes::new(&disc).unwrap().unwrap();
        assert_eq!(codes.words(), if extra { 3 } else { 2 }, "{extra}");
        for limits in [Limits::NATIVE, Limits::DVDAUTHOR] {
            let allocation = allocate(&disc, &limits).unwrap();
            let symbols = Symbols {
                disc: &disc,
                checkpoints,
                codes: &codes,
                allocation: &allocation,
            };
            let chains: Vec<Vec<Command>> = (0..codes.len()).map(|p| symbols.chain(p)).collect();
            for (state, values) in states(&disc, 2000).into_iter().enumerate() {
                let n = state % disc.scenes.len();
                let scene = disc.scenes[n].id;
                let mut gprms = [0u16; GPRMS as usize];
                gprms[0] = u16::try_from(n + 1).unwrap();
                for (id, field) in &allocation.fields {
                    gprms[usize::from(field.gprm)] |= values[id] << field.offset;
                }
                let code = codes.spell(checkpoints.named_in(scene), &values).unwrap();
                for (position, chain) in chains.iter().enumerate() {
                    let mut registers = gprms;
                    let shown = run(chain, &mut registers) as usize;
                    assert_eq!(
                        symbol_values(&codes, position)[shown - 1],
                        code.0[position],
                        "{extra}, {limits:?}: symbol {position} of {code} in {values:?}"
                    );
                    // Only the scratch and save-code registers change.
                    for g in 0..GPRMS {
                        if g != 1 && g != 2 {
                            assert_eq!(registers[usize::from(g)], gprms[usize::from(g)]);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn the_scene_field_follows_the_regions() {
    let disc = disc(false);
    let checkpoints = disc.checkpoints.as_ref().unwrap();
    let codes = SaveCodes::new(&disc).unwrap().unwrap();
    let allocation = allocate(&disc, &Limits::NATIVE).unwrap();
    let symbols = Symbols {
        disc: &disc,
        checkpoints,
        codes: &codes,
        allocation: &allocation,
    };
    // One set per run of scenes naming the same checkpoint: 1–3, 4–6, 7 and 8.
    let commands = symbols.checkpoint_number();
    let sets = commands
        .iter()
        .filter(|c| matches!(c, Command::Set(_)))
        .count();
    assert_eq!(sets, 4);
    for (n, expected) in [(1, 0), (3, 0), (4, 1), (6, 1), (7, 2), (8, 0)] {
        let mut gprms = [0u16; GPRMS as usize];
        gprms[0] = n;
        let mut commands = commands.clone();
        commands.push(Command::JumpMenu(MenuRef {
            titleset: LOCAL,
            menu: 0,
        }));
        run(&commands, &mut gprms);
        assert_eq!(gprms[1], expected, "scene {n}");
    }
}

#[test]
fn each_symbol_has_a_screen_for_each_value_its_bits_can_take() {
    let disc = disc(false);
    let codes = SaveCodes::new(&disc).unwrap().unwrap();
    let screens = symbol_screens(&codes);
    assert_eq!(screens.len(), codes.len());
    let last = codes.len() - 1;
    for (position, screens) in screens.iter().enumerate() {
        assert_eq!(screens.len(), 1 << codes.symbol_bits(position).count_ones());
        for (scene, still) in screens {
            assert_eq!(scene.still, still.screen.still());
            let targets: Vec<Option<SceneId>> =
                scene.buttons.iter().map(|b| b.action.go_to).collect();
            let mut expected = vec![Some(SceneId::PAUSE_MENU), Some(SceneId::DISPATCHER)];
            if position < last {
                expected.insert(0, Some(SceneId::save_code(position + 1)));
            }
            assert_eq!(targets, expected);
        }
    }
}
