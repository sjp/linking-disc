//! Exploring a disc a part at a time: a small game of an island and an age that resets
//! its own state on entry, explored with the options `exploration_options` gives
//! (dead bits, the age as a region with the island's state as its frame, the screens'
//! frame, menu by menu), reaches the same menus as the exploration of every state,
//! through fewer states, and its paths play as reported.

use std::collections::BTreeSet;

use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, MenuRef, compile};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, Checkpoints, Condition, ContentHash, Disc, Effect, Life,
    MediaKind, MediaRef, Scene, SceneId, SourceRect, SourceSize, Variable, VariableId, Variant,
    VideoStandard,
};
use ld_vm::{
    Finding, FindingKind, Options, Report, Vm, check, checkpoint_codes, exploration_options,
};

/// The island's switches, kept for the whole game but not in save codes.
const SWITCH: VariableId = VariableId(1);
const OTHER_SWITCH: VariableId = VariableId(2);
/// A switch of the island nothing changes.
const STUCK: VariableId = VariableId(3);
/// Whether the page of the age was taken, kept in save codes.
const PAGE: VariableId = VariableId(4);
/// The age's lever, which play resets on entering the age.
const LEVER: VariableId = VariableId(5);

fn still(n: u8) -> MediaRef {
    MediaRef {
        hash: ContentHash([n; 32]),
        kind: MediaKind::Still,
    }
}

fn button(id: u32, effects: Vec<Effect>, go_to: Option<u32>, when: Option<Condition>) -> Button {
    let left = 20 + 130 * id as i32;
    Button {
        id: ButtonId(id),
        rect: SourceRect {
            left,
            top: 60,
            right: left + 120,
            bottom: 280,
        },
        action: Action {
            effects,
            go_to: go_to.map(SceneId),
        },
        hint: ButtonHint::Use,
        when,
    }
}

fn scene(id: u32, buttons: Vec<Button>, variants: Vec<Variant>) -> Scene {
    Scene {
        id: SceneId(id),
        still: still(id as u8),
        variants,
        on_enter: Vec::new(),
        buttons,
        source_size: SourceSize {
            width: 544,
            height: 333,
        },
    }
}

fn toggle(variable: VariableId) -> Vec<Effect> {
    vec![Effect::Toggle { variable }]
}

fn variant(when: Condition, n: u8) -> Variant {
    Variant {
        when,
        still: still(n),
    }
}

/// The island, scenes 100 and 101, and the age, scenes 200 and 201. On the island a
/// switch in each scene, and scene 101 looks different with the switch of scene 100
/// on once the age's page is taken, or with its own switch on, or with a switch that
/// nothing turns on (a look no play shows). The book in scene 100 links to the age;
/// there, the lever in scene 200 opens the way to scene 201, where the page is.
fn game() -> Disc {
    let island = scene(
        100,
        vec![
            button(0, toggle(SWITCH), None, None),
            button(1, Vec::new(), Some(101), None),
            button(2, Vec::new(), Some(200), None),
        ],
        vec![variant(Condition::equals(SWITCH, 1), 110)],
    );
    let tower = scene(
        101,
        vec![
            button(0, toggle(OTHER_SWITCH), None, None),
            button(1, Vec::new(), Some(100), None),
        ],
        vec![
            variant(
                Condition::And(vec![
                    Condition::equals(SWITCH, 1),
                    Condition::equals(PAGE, 1),
                ]),
                111,
            ),
            variant(Condition::equals(OTHER_SWITCH, 1), 112),
            variant(Condition::equals(STUCK, 1), 113),
        ],
    );
    let arrival = scene(
        200,
        vec![
            button(0, toggle(LEVER), None, None),
            button(1, Vec::new(), Some(201), Some(Condition::equals(LEVER, 1))),
            button(2, Vec::new(), Some(100), None),
        ],
        vec![variant(Condition::equals(LEVER, 1), 210)],
    );
    let vault = scene(
        201,
        vec![
            button(
                0,
                vec![Effect::Set {
                    variable: PAGE,
                    value: 1,
                }],
                None,
                Some(Condition::equals(PAGE, 0)),
            ),
            button(1, Vec::new(), Some(200), None),
        ],
        vec![variant(Condition::equals(PAGE, 1), 211)],
    );
    let variable = |id, life| Variable {
        id,
        values: 2,
        initial: 0,
        life,
    };
    let age = vec![SceneId(200), SceneId(201)];
    Disc {
        scenes: vec![island, tower, arrival, vault],
        entry: SceneId(100),
        variables: vec![
            variable(SWITCH, Life::Game),
            variable(OTHER_SWITCH, Life::Game),
            variable(STUCK, Life::Game),
            variable(PAGE, Life::Progress),
            variable(LEVER, Life::Local(age.clone())),
        ],
        checkpoints: Some(Checkpoints {
            scenes: vec![SceneId(100), SceneId(200)],
            kept: Vec::new(),
            restore: Vec::new(),
            regions: vec![
                ld_ir::Region {
                    checkpoint: SceneId(100),
                    scenes: vec![SceneId(100), SceneId(101)],
                },
                ld_ir::Region {
                    checkpoint: SceneId(200),
                    scenes: age,
                },
            ],
        }),
        pages: None,
    }
}

fn program(disc: &Disc, limits: &Limits) -> CompiledDisc {
    compile(
        disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        limits,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// The options of the exploration of every state, as `compile_pruned` starts from.
fn every_state(disc: &Disc) -> Options {
    Options {
        allow: [FindingKind::UnusedMenu, FindingKind::UnreachableMenu].into(),
        codes: checkpoint_codes(disc),
        ..Options::default()
    }
}

/// The menus a report has play reach, and those it finds no play reaches.
fn reached(report: &Report) -> (BTreeSet<MenuRef>, BTreeSet<Finding>) {
    let menus = report.paths.iter().map(|p| p.menu).collect();
    let unreached = report
        .findings
        .iter()
        .chain(&report.allowed)
        .filter(|f| {
            matches!(
                f.kind(),
                FindingKind::UnusedMenu | FindingKind::UnreachableMenu
            )
        })
        .copied()
        .collect();
    (menus, unreached)
}

#[test]
fn a_part_at_a_time_reaches_what_every_state_reaches() {
    let disc = game();
    for limits in [Limits::NATIVE, Limits::DVDAUTHOR] {
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        assert_eq!(split.regions.len(), 1, "the age is a region");
        assert_eq!(
            split.regions[0].scenes,
            BTreeSet::from([SceneId(200), SceneId(201)])
        );
        assert!(split.screen_frame.iter().any(|&b| b != 0));

        let every = check(&program, &full);
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        assert!(
            parts.states < every.states,
            "{} states, against {}",
            parts.states,
            every.states
        );
        // The look no play shows is found, and the switch's look after the page.
        let (menus, unreached) = reached(&parts);
        assert!(unreached.iter().any(|f| matches!(
            f,
            Finding::UnusedMenu { scene, .. } if *scene == SceneId(101)
        )));
        let looks = |scene: SceneId| {
            menus
                .iter()
                .filter(|&&m| program.menu(m).unwrap().scene == scene)
                .count()
        };
        assert_eq!(looks(SceneId(101)), 3);

        // Every path plays as reported, to its menu with its registers.
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm
                .replay(&path.keys)
                .unwrap_or_else(|e| panic!("{e}"))
                .last()
                .state;
            assert_eq!(state.menu, path.menu);
            assert_eq!(Some(state.registers.gprms), path.gprms);
        }
    }
}

#[test]
fn a_dead_bit_read_is_found() {
    let disc = game();
    let limits = Limits::NATIVE;
    let program = program(&disc, &limits);
    let mut split = exploration_options(&disc, &limits, &every_state(&disc)).unwrap();
    // Take the island's switch as dead in its own scene.
    let field = ld_compile::allocate(&disc, &limits)
        .unwrap()
        .field(SWITCH)
        .copied()
        .unwrap();
    split.dead.get_mut(&SceneId(100)).unwrap()[usize::from(field.gprm)] |= field.mask();
    let report = check(&program, &split);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind() == FindingKind::DeadRead),
        "{:?}",
        report.findings
    );
}

#[test]
fn regions_need_no_game_long_state_of_their_own() {
    // An age that reads the island's switch is explored with the rest.
    let mut disc = game();
    disc.scenes[2]
        .variants
        .push(variant(Condition::equals(SWITCH, 1), 212));
    let split = exploration_options(&disc, &Limits::NATIVE, &every_state(&disc)).unwrap();
    assert!(split.regions.is_empty());
}
