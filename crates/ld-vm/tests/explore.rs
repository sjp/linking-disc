//! Exploring a disc a part at a time: a small game of an island and an age that resets
//! its own state on entry, explored with the options `exploration_options` gives
//! (dead bits, the age as a region with the island's state as its frame, the screens'
//! frame, the island's puzzles as areas, menu by menu), reaches the same menus as the
//! exploration of every state, through fewer states, and its paths play as reported.
//! Two puzzles of the island add their states to each other's rather than multiply
//! them, and so do a book whose page only its own scene keeps and a puzzle that shows
//! a switch read with the rest of the island; a puzzle that play cannot set back from
//! within its own scenes is found. The disc's own screens shown in the age are explored
//! once for what they read, not once for every state of the age. A panel whose check
//! reads a flag kept beside each control keeps its controls apart, unless something
//! else changes the flags; taken apart by components, a close-up's buttons are pressed
//! only with the values that show them, and a flag its control's buttons flip is taken
//! with the control. The island's walks, which read nothing, are explored once rather
//! than once for every value of the island's shared state. A lever of the age whose
//! bits a panel's control shares is the lever's own in its scenes, and the screens
//! shown there are a way there and back. A control that goes round past its last
//! position never reaches the bit above its field, dead in its close-up.

use std::collections::BTreeSet;

use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, MenuRef, compile};
use ld_ir::{
    Action, AtEnd, Button, ButtonHint, ButtonId, Checkpoints, Condition, ContentHash, Disc, Effect,
    Life, MediaKind, MediaRef, Scene, SceneId, SourceRect, SourceSize, Variable, VariableId,
    Variant, VideoStandard,
};
use ld_vm::{
    Finding, FindingKind, Look, Options, Pruned, Report, Vm, check, check_confirming,
    checkpoint_codes, compile_pruned, component_options, exploration_options,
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
/// The dials of two puzzles of the island, kept for the whole game.
const DIAL_A: VariableId = VariableId(6);
const DIAL_B: VariableId = VariableId(7);
/// The page of a book, which only the book's scene keeps.
const BOOK_PAGE: VariableId = VariableId(8);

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
            clips: Vec::new(),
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
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    }
}

fn toggle(variable: VariableId) -> Vec<Effect> {
    vec![Effect::Toggle { variable }]
}

fn variant(when: Condition, n: u8) -> Variant {
    Variant {
        when,
        still: still(n),
        motion: None,
        cue: None,
        sound: None,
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
        opening: Vec::new(),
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

/// The number of areas outside the age (whose lever is an area within it).
fn island_areas(options: &Options) -> usize {
    options
        .areas
        .iter()
        .filter(|a| a.scenes.iter().all(|s| s.0 < 200 || s.0 >= 300))
        .count()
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

/// The scenes of `menus`.
fn scenes(program: &CompiledDisc, menus: &BTreeSet<MenuRef>) -> BTreeSet<SceneId> {
    menus
        .iter()
        .map(|&m| program.menu(m).unwrap().scene)
        .collect()
}

/// Explores `program` (compiled from `disc` under `limits`) by components, as
/// `compile_pruned` does, and checks it against `every` (the exploration of every
/// state): it reaches every menu of the game's scenes that `every` reaches, and finds
/// play on the machine that shows each of them, whose path plays to the menu with its
/// registers. Returns the report and the game's menus it reaches that `every` does
/// not, which no play shows (those found from a combination of values that no play
/// gives): these have no play found, and are reported as unconfirmed.
fn by_components(
    disc: &Disc,
    limits: &Limits,
    program: &CompiledDisc,
    every: &Report,
) -> (Report, BTreeSet<MenuRef>) {
    let options = component_options(disc, limits, &every_state(disc)).unwrap();
    assert!(!options.components.is_empty());
    let mut allowed = options.allow.clone();
    allowed.insert(FindingKind::UnconfirmedMenu);
    let parts = check(
        program,
        &Options {
            allow: allowed,
            ..options
        },
    );
    assert!(parts.passed(), "{:?}", parts.findings);
    let (menus, _) = reached(&parts);
    let (every_menus, _) = reached(every);
    let game = |m: &MenuRef| !program.menu(*m).unwrap().scene.is_screen();
    let missing: Vec<&MenuRef> = every_menus
        .iter()
        .filter(|m| game(m) && !menus.contains(m))
        .collect();
    assert!(missing.is_empty(), "not reached: {missing:?}");
    let extra: BTreeSet<MenuRef> = menus
        .iter()
        .filter(|m| game(m) && !every_menus.contains(m))
        .copied()
        .collect();
    let vm = Vm::new(program);
    for path in &parts.paths {
        if path.unconfirmed {
            assert!(!every_menus.contains(&path.menu), "{path:?}");
            assert!(parts.allowed.contains(&Finding::UnconfirmedMenu {
                menu: path.menu,
                scene: path.scene,
            }));
            continue;
        }
        let state = vm
            .replay(&path.keys)
            .unwrap_or_else(|e| panic!("{e}"))
            .last()
            .state;
        assert_eq!(state.menu, path.menu, "{path:?}");
        assert_eq!(Some(state.registers.gprms), path.gprms);
    }
    for m in &extra {
        assert!(parts.paths.iter().any(|p| p.menu == *m && p.unconfirmed));
    }
    (parts, extra)
}

/// The looks of the game's scenes a report has play reach, whatever menus the program
/// made for them.
fn game_looks(program: &CompiledDisc, report: &Report) -> BTreeSet<(SceneId, String)> {
    report
        .paths
        .iter()
        .filter(|p| !program.menu(p.menu).unwrap().scene.is_screen())
        .map(|p| (p.scene, look_name(&p.look)))
        .collect()
}

/// The looks of the disc's own screens a report has play reach.
fn screen_looks(program: &CompiledDisc, report: &Report) -> BTreeSet<(SceneId, String)> {
    report
        .paths
        .iter()
        .filter(|p| program.menu(p.menu).unwrap().scene.is_screen())
        .map(|p| (p.scene, look_name(&p.look)))
        .collect()
}

/// A look's still and buttons, written out.
fn look_name(look: &Option<Look>) -> String {
    format!("{look:?}")
}

/// Checks that `pruned` reaches every look of the game's scenes that `every` reaches
/// in `program` (the disc compiled whole), and returns the looks it reaches besides,
/// each of them unconfirmed.
fn pruned_reaches_every_look(
    pruned: &Pruned,
    program: &CompiledDisc,
    every: &Report,
) -> BTreeSet<(SceneId, String)> {
    assert!(pruned.report.passed(), "{:?}", pruned.report.findings);
    let reached = game_looks(&pruned.program, &pruned.report);
    let wanted = game_looks(program, every);
    let missing: Vec<_> = wanted.difference(&reached).collect();
    assert!(missing.is_empty(), "not reached: {missing:?}");
    // The disc's own screens are explored with every value they are shown with: the
    // save code's symbols of every state play reaches, say.
    let screens = screen_looks(&pruned.program, &pruned.report);
    let missing: Vec<_> = screen_looks(program, every)
        .difference(&screens)
        .cloned()
        .collect();
    assert!(missing.is_empty(), "screens not reached: {missing:?}");
    let extra: BTreeSet<_> = reached.difference(&wanted).cloned().collect();
    for (scene, look) in &extra {
        assert!(
            pruned
                .report
                .paths
                .iter()
                .any(|p| p.scene == *scene && look_name(&p.look) == *look && p.unconfirmed),
            "{scene} {look:?}"
        );
    }
    extra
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
        assert_eq!(
            by_components(&disc, &limits, &program, &every).1,
            BTreeSet::new()
        );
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
    // An age that reads the island's switch is explored with that switch: it is not
    // a region with the island's state as its frame, only one that keeps its lever,
    // whose frame is the rest.
    let mut disc = game();
    disc.scenes[2]
        .variants
        .push(variant(Condition::equals(SWITCH, 1), 212));
    let limits = Limits::NATIVE;
    let split = exploration_options(&disc, &limits, &every_state(&disc)).unwrap();
    let field = ld_compile::allocate(&disc, &limits)
        .unwrap()
        .field(SWITCH)
        .copied()
        .unwrap();
    assert!(
        split
            .regions
            .iter()
            .all(|r| r.frame[usize::from(field.gprm)] & field.mask() == 0)
    );
}

/// A puzzle of the island off scene 102: a dial of `values` positions in scene
/// `first`, which a button turns on by one and which the scene shows; the scene after
/// it, which shows whether the dial is at its middle position, and whose door, open
/// with the dial at its last position, leads to a third scene that reads nothing and
/// leads back to scene 102.
fn puzzle(dial: VariableId, values: u16, first: u32) -> (Vec<Scene>, Variable) {
    let n = first as u8;
    let turn = vec![Effect::Add {
        variable: dial,
        amount: 1,
        at_end: AtEnd::Wrap,
    }];
    let dial_scene = scene(
        first,
        vec![
            button(0, turn, None, None),
            button(1, Vec::new(), Some(102), None),
            button(2, Vec::new(), Some(first + 1), None),
        ],
        (1..values)
            .map(|v| variant(Condition::equals(dial, v), n + v as u8))
            .collect(),
    );
    let door = scene(
        first + 1,
        vec![
            button(0, Vec::new(), Some(first), None),
            button(
                1,
                Vec::new(),
                Some(first + 2),
                Some(Condition::equals(dial, values - 1)),
            ),
        ],
        vec![variant(Condition::equals(dial, values / 2), n + 20)],
    );
    let beyond = scene(
        first + 2,
        vec![button(0, Vec::new(), Some(102), None)],
        Vec::new(),
    );
    let variable = Variable {
        id: dial,
        values,
        initial: 0,
        life: Life::Game,
    };
    (vec![dial_scene, door, beyond], variable)
}

/// [`game`] with scene 100 leading to scene 102, which leads back and to the puzzles
/// given.
fn game_with(puzzles: &[(VariableId, u16, u32)]) -> Disc {
    let mut disc = game();
    disc.scenes[0]
        .buttons
        .push(button(3, Vec::new(), Some(102), None));
    let mut buttons = vec![button(0, Vec::new(), Some(100), None)];
    for (i, &(dial, values, first)) in puzzles.iter().enumerate() {
        buttons.push(button(i as u32 + 1, Vec::new(), Some(first), None));
        let (scenes, variable) = puzzle(dial, values, first);
        disc.scenes.extend(scenes);
        disc.variables.push(variable);
    }
    disc.scenes.push(scene(102, buttons, Vec::new()));
    disc.scenes.sort_by_key(|s| s.id);
    let island = &mut disc.checkpoints.as_mut().unwrap().regions[0].scenes;
    island.extend(
        disc.scenes
            .iter()
            .map(|s| s.id)
            .filter(|s| s.0 == 102 || s.0 >= 300),
    );
    disc
}

const PUZZLE_A: (VariableId, u16, u32) = (DIAL_A, 6, 300);
const PUZZLE_B: (VariableId, u16, u32) = (DIAL_B, 5, 400);

#[test]
fn two_puzzles_add_their_states() {
    let limits = Limits::NATIVE;
    let states = |puzzles: &[(VariableId, u16, u32)]| {
        let disc = game_with(puzzles);
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        assert_eq!(
            island_areas(&split),
            puzzles.len(),
            "each puzzle is an area"
        );
        assert_eq!(
            split.regions.iter().filter(|r| r.loose != [0; 16]).count(),
            puzzles.len(),
            "each puzzle is a region with its bits loose"
        );
        let every = check(&program, &full);
        assert_eq!(
            by_components(&disc, &limits, &program, &every).1,
            BTreeSet::new()
        );
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
        }
        (parts.states, every.states)
    };
    let (none, none_every) = states(&[]);
    let (a, a_every) = states(&[PUZZLE_A]);
    let (b, b_every) = states(&[PUZZLE_B]);
    let (both, both_every) = states(&[PUZZLE_A, PUZZLE_B]);
    println!(
        "taken apart: {none}, {a}, {b}, {both}; every state: {none_every}, {a_every}, \
         {b_every}, {both_every}"
    );
    // Each puzzle adds its own states, whatever the other's position.
    assert!(
        both <= a + b - none + 2,
        "both puzzles: {both} states, against {a} and {b} for each alone and {none} for \
         neither"
    );
    // The exploration of every state multiplies them.
    assert!(both_every > a_every + b_every);
}

/// `disc` with the first puzzle's dial turned in the door's scene, 301, rather than
/// in its own, 300.
fn dial_in_door(mut disc: Disc) -> Disc {
    let turn = disc
        .scenes
        .iter_mut()
        .find(|s| s.id == SceneId(300))
        .unwrap()
        .buttons
        .remove(0);
    disc.scenes
        .iter_mut()
        .find(|s| s.id == SceneId(301))
        .unwrap()
        .buttons[0] = turn;
    disc
}

#[test]
fn menus_only_values_taken_apart_reach_are_reported_unconfirmed() {
    // The dial is turned in the door's scene and kept for the whole game, so taken
    // apart its every position is taken back to the dial's scene, where play shows
    // only the positions it leaves the puzzle with. Those menus are kept, with the
    // way the exploration found, and reported; every other menu has play found on
    // the machine.
    let disc = dial_in_door(walk_beyond(game_with(&[PUZZLE_A])));
    let limits = Limits::NATIVE;
    let program = program(&disc, &limits);
    let full = every_state(&disc);
    let every = check(&program, &full);
    let options = component_options(&disc, &limits, &full).unwrap();
    let report = check(&program, &options);
    assert!(!report.passed());
    let unconfirmed: BTreeSet<MenuRef> = report
        .findings
        .iter()
        .map(|f| match f {
            Finding::UnconfirmedMenu { menu, scene } => {
                assert_eq!(*scene, SceneId(300));
                *menu
            }
            f => panic!("{f}"),
        })
        .collect();
    let (every_menus, _) = reached(&every);
    assert!(!unconfirmed.is_empty());
    assert!(unconfirmed.is_disjoint(&every_menus));
    let vm = Vm::new(&program);
    for path in &report.paths {
        assert_eq!(path.unconfirmed, unconfirmed.contains(&path.menu));
        if !path.unconfirmed {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
        }
    }
    // Every menu of the game play shows is among them.
    let (menus, _) = reached(&report);
    assert!(
        every_menus
            .iter()
            .filter(|&&m| !program.menu(m).unwrap().scene.is_screen())
            .all(|m| menus.contains(m))
    );
}

#[test]
fn without_the_witness_search_every_path_is_the_way_the_exploration_found() {
    let disc = dial_in_door(walk_beyond(game_with(&[PUZZLE_A])));
    let limits = Limits::NATIVE;
    let program = program(&disc, &limits);
    let options = component_options(&disc, &limits, &every_state(&disc)).unwrap();
    let confirmed = check(&program, &options);
    let mut asked = 0;
    let unconfirmed = check_confirming(&program, &options, |report| {
        asked += 1;
        assert!(report.paths.iter().all(|p| p.unconfirmed));
        false
    });
    assert_eq!(asked, 1);
    // The same menus, states and findings, but for the menus with no play found.
    assert_eq!(unconfirmed.states, confirmed.states);
    let menus = |r: &Report| r.paths.iter().map(|p| p.menu).collect::<Vec<_>>();
    assert_eq!(menus(&unconfirmed), menus(&confirmed));
    assert!(unconfirmed.paths.iter().all(|p| p.unconfirmed));
    let other = |r: &Report| {
        r.findings
            .iter()
            .chain(&r.allowed)
            .filter(|f| f.kind() != FindingKind::UnconfirmedMenu)
            .copied()
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(other(&unconfirmed), other(&confirmed));
    let unconfirmed_findings = unconfirmed
        .findings
        .iter()
        .filter(|f| f.kind() == FindingKind::UnconfirmedMenu)
        .count();
    assert_eq!(unconfirmed_findings, unconfirmed.paths.len());
    // Asked for, the search gives the same report as the check.
    assert_eq!(check_confirming(&program, &options, |_| true), confirmed);
}

#[test]
fn a_puzzle_play_cannot_set_back_is_found() {
    // The first puzzle's dial is turned in the door's scene, which play cannot leave
    // back to the dial's: so play that comes back to the dial's scene through scene
    // 102 shows a position there that it cannot give from within the puzzle. Scene
    // 102 also leads to the scene beyond the door, so that the walks between them,
    // whose frame holds the dial, are entered there as they are at scene 102.
    let disc = dial_in_door(walk_beyond(game_with(&[PUZZLE_A])));
    let limits = Limits::NATIVE;
    let program = program(&disc, &limits);
    let full = every_state(&disc);
    let split = exploration_options(&disc, &limits, &full).unwrap();
    assert_eq!(island_areas(&split), 1);
    let report = check(&program, &split);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.kind() == FindingKind::DeadRead),
        "{:?}",
        report.findings
    );
    // The exploration of every state shows the dial's scene at every position, and so
    // does the build's check, which explores the puzzle with the rest of the island.
    let every = check(&program, &full);
    // Taken apart, the dial is held for the whole game, and its every position
    // the door's scene gives is taken back to the dial's scene through scene
    // 102: that scene is also explored at the positions play cannot take there.
    // No play is found for them, and they are reported as unconfirmed.
    let (_, extra) = by_components(&disc, &limits, &program, &every);
    assert!(!extra.is_empty());
    assert_eq!(scenes(&program, &extra), BTreeSet::from([SceneId(300)]));
    assert!(every.passed(), "{:?}", every.findings);
    let pruned = compile_pruned(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &limits,
        &Options::default(),
    )
    .unwrap();
    // The build keeps the dial's scene at the positions reached apart, unconfirmed.
    let kept = pruned_reaches_every_look(&pruned, &program, &every);
    assert!(!kept.is_empty());
    assert!(kept.iter().all(|(scene, _)| *scene == SceneId(300)));
}

/// `disc` with a button in scene 102 to the scene beyond the first puzzle's door.
fn walk_beyond(mut disc: Disc) -> Disc {
    let hub = disc
        .scenes
        .iter_mut()
        .find(|s| s.id == SceneId(102))
        .unwrap();
    let id = hub.buttons.len() as u32;
    hub.buttons
        .push(button(id, Vec::new(), Some(PUZZLE_A.2 + 2), None));
    disc
}

/// A book off scene 102, in scene 500: a button turns its page on by one, going round,
/// and each page has its own look. The page is the scene's own, back at the first
/// whenever play opens the book.
fn book(pages: u16) -> (Scene, Variable) {
    let turn = vec![Effect::Add {
        variable: BOOK_PAGE,
        amount: 1,
        at_end: AtEnd::Wrap,
    }];
    let book = scene(
        500,
        vec![
            button(0, turn, None, None),
            button(1, Vec::new(), Some(102), None),
        ],
        (1..pages)
            .map(|p| variant(Condition::equals(BOOK_PAGE, p), 120 + p as u8))
            .collect(),
    );
    let variable = Variable {
        id: BOOK_PAGE,
        values: pages,
        initial: 0,
        life: Life::Local(vec![SceneId(500)]),
    };
    (book, variable)
}

/// [`game_with`] the first puzzle, if `puzzle`, its door's scene also showing whether
/// the switch of scene 100 is on (which scene 101 reads with the age's page), and the
/// book, if `pages` is not 0.
fn game_with_book(puzzle: bool, pages: u16) -> Disc {
    let puzzles: &[(VariableId, u16, u32)] = if puzzle { &[PUZZLE_A] } else { &[] };
    let mut disc = game_with(puzzles);
    if puzzle {
        let door = disc
            .scenes
            .iter_mut()
            .find(|s| s.id == SceneId(PUZZLE_A.2 + 1))
            .unwrap();
        door.variants
            .push(variant(Condition::equals(SWITCH, 1), 130));
    }
    if pages > 0 {
        let (book, variable) = book(pages);
        let island = disc
            .scenes
            .iter_mut()
            .find(|s| s.id == SceneId(102))
            .unwrap();
        let id = island.buttons.len() as u32;
        island.buttons.push(button(id, Vec::new(), Some(500), None));
        disc.scenes.push(book);
        disc.variables.push(variable);
        disc.checkpoints.as_mut().unwrap().regions[0]
            .scenes
            .push(SceneId(500));
    }
    disc
}

#[test]
fn a_book_and_a_puzzle_showing_a_shared_switch_add_their_states() {
    let limits = Limits::NATIVE;
    let states = |puzzle: bool, pages: u16| {
        let disc = game_with_book(puzzle, pages);
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        assert_eq!(
            island_areas(&split),
            usize::from(puzzle),
            "the puzzle is an area"
        );
        let regions = split
            .regions
            .iter()
            .filter(|r| r.scenes.contains(&SceneId(500)))
            .count();
        assert_eq!(regions, usize::from(pages > 0), "the book is a region");
        let every = check(&program, &full);
        assert_eq!(
            by_components(&disc, &limits, &program, &every).1,
            BTreeSet::new()
        );
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
        }
        (parts.states, every.states)
    };
    let pages = 12;
    let (none, none_every) = states(false, 0);
    let (puzzle, puzzle_every) = states(true, 0);
    let (book, book_every) = states(false, pages);
    let (both, both_every) = states(true, pages);
    println!(
        "taken apart: {none}, {puzzle}, {book}, {both}; every state: {none_every}, \
         {puzzle_every}, {book_every}, {both_every}"
    );
    // The puzzle and the book each add their own states.
    assert!(
        both <= puzzle + book - none + 2,
        "both: {both} states, against {puzzle} and {book} for each alone and {none} for \
         neither"
    );
    // The exploration of every state multiplies them.
    assert!(both_every > puzzle_every + book_every);
}

/// [`game`] with the age's lever a dial of `values` positions, which its button turns
/// on by one and its scene shows.
fn game_with_age_dial(values: u16) -> Disc {
    let mut disc = game();
    let arrival = &mut disc.scenes[2];
    arrival.buttons[0].action.effects = vec![Effect::Add {
        variable: LEVER,
        amount: 1,
        at_end: AtEnd::Wrap,
    }];
    arrival.variants = (1..values)
        .map(|v| variant(Condition::equals(LEVER, v), 140 + v as u8))
        .collect();
    let lever = disc.variables.iter_mut().find(|v| v.id == LEVER).unwrap();
    lever.values = values;
    disc
}

#[test]
fn the_screens_shown_in_an_age_are_explored_once_for_its_state() {
    let limits = Limits::NATIVE;
    let states = |values: u16| {
        let disc = game_with_age_dial(values);
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        let every = check(&program, &full);
        assert_eq!(
            by_components(&disc, &limits, &program, &every).1,
            BTreeSet::new()
        );
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
            assert_eq!(Some(state.registers.gprms), path.gprms);
        }
        (parts.states, every.states)
    };
    let (few, few_every) = states(4);
    let (many, many_every) = states(8);
    println!("taken apart: {few}, {many}; every state: {few_every}, {many_every}");
    // Each position adds the states of the age's two scenes, not of the screens shown
    // from them, which are explored once for what they read.
    assert!(many - few <= 2 * 4, "{few} then {many} states");
}

/// The dial of a puzzle of the age, which play resets on entering the age.
const AGE_DIAL: VariableId = VariableId(9);

/// [`game`] with a puzzle in the age off scene 200: a dial of `values` positions in
/// scene 202, which a button turns on by one and which the scene shows, and a door in
/// scene 203, open with the dial at its last position, which shows whether the dial is
/// at its middle position. The dial is the age's own, as is its lever.
fn game_with_age_puzzle(values: u16) -> Disc {
    let mut disc = game();
    disc.scenes[2]
        .buttons
        .push(button(3, Vec::new(), Some(202), None));
    let turn = vec![Effect::Add {
        variable: AGE_DIAL,
        amount: 1,
        at_end: AtEnd::Wrap,
    }];
    disc.scenes.push(scene(
        202,
        vec![
            button(0, turn, None, None),
            button(1, Vec::new(), Some(200), None),
            button(2, Vec::new(), Some(203), None),
        ],
        (1..values)
            .map(|v| variant(Condition::equals(AGE_DIAL, v), 150 + v as u8))
            .collect(),
    ));
    disc.scenes.push(scene(
        203,
        vec![
            button(0, Vec::new(), Some(202), None),
            button(
                1,
                Vec::new(),
                Some(201),
                Some(Condition::equals(AGE_DIAL, values - 1)),
            ),
        ],
        vec![variant(Condition::equals(AGE_DIAL, values / 2), 170)],
    ));
    let age: Vec<SceneId> = [200, 201, 202, 203].map(SceneId).to_vec();
    for v in &mut disc.variables {
        if v.id == LEVER {
            v.life = Life::Local(age.clone());
        }
    }
    disc.variables.push(Variable {
        id: AGE_DIAL,
        values,
        initial: 0,
        life: Life::Local(age.clone()),
    });
    disc.checkpoints.as_mut().unwrap().regions[1].scenes = age;
    disc
}

#[test]
fn the_age_puzzles_add_their_states() {
    let limits = Limits::NATIVE;
    let states = |values: u16| {
        let disc = game_with_age_puzzle(values);
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        // The lever and the dial are areas within the age.
        let within: Vec<BTreeSet<SceneId>> = split.areas.iter().map(|a| a.scenes.clone()).collect();
        assert_eq!(
            within,
            [
                BTreeSet::from([SceneId(200)]),
                BTreeSet::from([SceneId(202), SceneId(203)])
            ]
        );
        let every = check(&program, &full);
        assert_eq!(
            by_components(&disc, &limits, &program, &every).1,
            BTreeSet::new()
        );
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
            assert_eq!(Some(state.registers.gprms), path.gprms);
        }
        (parts.states, every.states)
    };
    let (few, few_every) = states(4);
    let (many, many_every) = states(8);
    println!("taken apart: {few}, {many}; every state: {few_every}, {many_every}");
    // Each position adds the states of the dial's two scenes only, with the age's page
    // taken or not, not of the age's other scenes.
    assert!(many - few <= 2 * 2 * 4, "{few} then {many} states");
}

/// The two controls of a panel, which play resets on entering the panel.
const CONTROL_A: VariableId = VariableId(10);
const CONTROL_B: VariableId = VariableId(11);

/// [`game`] with a panel off scene 100: its card, scene 600, which shows the controls
/// at rest, and a close-up of each of its two controls, scenes 601 and 602, where a
/// button turns the control on by one, going round, and the scene shows it. Each
/// control has `values` positions, kept in the three scenes.
fn game_with_panel(values: u16) -> Disc {
    let mut disc = game();
    disc.scenes[0]
        .buttons
        .push(button(3, Vec::new(), Some(600), None));
    disc.scenes.push(scene(
        600,
        vec![
            button(0, Vec::new(), Some(100), None),
            button(1, Vec::new(), Some(601), None),
            button(2, Vec::new(), Some(602), None),
        ],
        Vec::new(),
    ));
    for (id, control, n) in [(601, CONTROL_A, 180), (602, CONTROL_B, 200)] {
        let turn = vec![Effect::Add {
            variable: control,
            amount: 1,
            at_end: AtEnd::Wrap,
        }];
        disc.scenes.push(scene(
            id,
            vec![
                button(0, turn, None, None),
                button(1, Vec::new(), Some(600), None),
            ],
            (1..values)
                .map(|v| variant(Condition::equals(control, v), n + v as u8))
                .collect(),
        ));
    }
    let panel: Vec<SceneId> = [600, 601, 602].map(SceneId).to_vec();
    for control in [CONTROL_A, CONTROL_B] {
        disc.variables.push(Variable {
            id: control,
            values,
            initial: 0,
            life: Life::Local(panel.clone()),
        });
    }
    disc.checkpoints.as_mut().unwrap().regions[0]
        .scenes
        .extend(panel);
    disc
}

#[test]
fn the_controls_of_a_panel_add_their_states() {
    let limits = Limits::NATIVE;
    let states = |values: u16| {
        let disc = game_with_panel(values);
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        // Each control is an area of its close-up.
        for close_up in [601, 602] {
            assert!(
                split
                    .areas
                    .iter()
                    .any(|a| a.scenes == BTreeSet::from([SceneId(close_up)]))
            );
        }
        let every = check(&program, &full);
        assert_eq!(
            by_components(&disc, &limits, &program, &every).1,
            BTreeSet::new()
        );
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
            assert_eq!(Some(state.registers.gprms), path.gprms);
        }
        (parts.states, every.states)
    };
    let (few, few_every) = states(4);
    let (many, many_every) = states(8);
    println!("taken apart: {few}, {many}; every state: {few_every}, {many_every}");
    // Each position adds a state on its control's close-up, with the age's page taken
    // or not, rather than one on every scene of the panel for each position of the
    // other control.
    assert!(many - few <= 2 * 2 * 4, "{few} then {many} states");
}

/// Which of the panel's controls are at the answer, a bit for each, kept beside them.
const AT_ANSWER: VariableId = VariableId(12);
/// The position of each control the panel's check wants.
const ANSWER: u16 = 2;

/// [`game_with_panel`] where each close-up's button keeps its control's bit of
/// [`AT_ANSWER`] as it turns the control, and a button on every card of the panel
/// opens a door, scene 603, with both controls at [`ANSWER`]; the door leads back to
/// scene 100.
fn game_with_checked_panel(values: u16) -> Disc {
    let mut disc = game_with_panel(values);
    let add = |variable, amount| Effect::Add {
        variable,
        amount,
        at_end: AtEnd::Wrap,
    };
    let subtract = |variable, amount| Effect::Subtract {
        variable,
        amount,
        at_end: AtEnd::Clamp,
    };
    let all = (1 << 2) - 1;
    for (place, (id, control)) in [(601, CONTROL_A), (602, CONTROL_B)].into_iter().enumerate() {
        let bit = 1 << place;
        let scene = disc
            .scenes
            .iter_mut()
            .find(|s| s.id == SceneId(id))
            .unwrap();
        let other = (0..values).filter(|&v| v != ANSWER - 1 && v != ANSWER);
        scene.buttons[0].when = Some(Condition::Or(
            other.map(|v| Condition::equals(control, v)).collect(),
        ));
        scene.buttons.push(button(
            2,
            vec![add(control, 1), add(AT_ANSWER, bit)],
            None,
            Some(Condition::equals(control, ANSWER - 1)),
        ));
        scene.buttons.push(button(
            3,
            vec![add(control, 1), subtract(AT_ANSWER, bit)],
            None,
            Some(Condition::equals(control, ANSWER)),
        ));
    }
    let panel = [600, 601, 602, 603];
    for scene in disc.scenes.iter_mut().filter(|s| panel.contains(&s.id.0)) {
        scene.buttons.push(button(
            4,
            Vec::new(),
            Some(603),
            Some(Condition::equals(AT_ANSWER, all)),
        ));
    }
    disc.scenes.push(scene(
        603,
        vec![button(0, Vec::new(), Some(100), None)],
        Vec::new(),
    ));
    let panel: Vec<SceneId> = panel[..3].iter().map(|&s| SceneId(s)).collect();
    disc.variables.push(Variable {
        id: AT_ANSWER,
        values: all + 1,
        initial: 0,
        life: Life::Local(panel),
    });
    disc.checkpoints.as_mut().unwrap().regions[0]
        .scenes
        .push(SceneId(603));
    disc
}

#[test]
fn a_panel_checked_by_flags_keeps_its_controls_apart() {
    let limits = Limits::NATIVE;
    let states = |values: u16| {
        let disc = game_with_checked_panel(values);
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        // Each control is an area of its close-up, which the flags summarise.
        for close_up in [601, 602] {
            let area = split
                .areas
                .iter()
                .find(|a| a.scenes == BTreeSet::from([SceneId(close_up)]))
                .unwrap();
            assert!(area.keys.iter().any(|&k| k != 0));
        }
        let every = check(&program, &full);
        // Taken apart, each close-up's buttons are pressed only with the values that
        // reach its look: no other look is reached.
        let (_, extra) = by_components(&disc, &limits, &program, &every);
        assert_eq!(extra, BTreeSet::new());
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        // The door opens.
        assert!(
            parts
                .paths
                .iter()
                .any(|p| program.menu(p.menu).unwrap().scene == SceneId(603))
        );
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
            assert_eq!(Some(state.registers.gprms), path.gprms);
        }
        (parts.states, every.states)
    };
    let (few, few_every) = states(4);
    let (many, many_every) = states(8);
    println!("taken apart: {few}, {many}; every state: {few_every}, {many_every}");
    // Each position adds a state on its control's close-up, for each value of the
    // flags, with the age's page taken or not.
    assert!(many - few <= 2 * 2 * 4 * 4, "{few} then {many} states");
}

#[test]
fn a_panel_button_is_pressed_only_with_the_values_that_show_it() {
    // On a close-up of the checked panel, the button that sets the control's flag is
    // shown only with the control one short of the answer. Were the close-up's
    // presses made with every position its control takes anywhere, that button would
    // be pressed with the control elsewhere and leave it past the answer with its
    // flag set, and the close-up would be explored at looks no play gives. With the
    // values kept for each state, the button is pressed only with the position that
    // shows it.
    let limits = Limits::NATIVE;
    let disc = game_with_checked_panel(4);
    let program = program(&disc, &limits);
    let every = check(&program, &every_state(&disc));
    assert!(every.passed(), "{:?}", every.findings);
    let (parts, extra) = by_components(&disc, &limits, &program, &every);
    assert_eq!(extra, BTreeSet::new());
    let close_ups = |report: &Report| {
        let (menus, _) = reached(report);
        menus
            .into_iter()
            .filter(|&m| [SceneId(601), SceneId(602)].contains(&program.menu(m).unwrap().scene))
            .collect::<BTreeSet<MenuRef>>()
    };
    assert_eq!(close_ups(&parts), close_ups(&every));
    assert!(parts.paths.iter().all(|p| !p.unconfirmed));
}

/// [`game_with_checked_panel`] where each close-up's button flips its control's bit
/// of [`AT_ANSWER`] as the control reaches or leaves the answer, rather than adding
/// or subtracting it.
fn game_with_flipped_panel(values: u16) -> Disc {
    let mut disc = game_with_checked_panel(values);
    for scene in disc
        .scenes
        .iter_mut()
        .filter(|s| [601, 602].contains(&s.id.0))
    {
        for effect in scene.buttons.iter_mut().flat_map(|b| &mut b.action.effects) {
            if let Effect::Add {
                variable: AT_ANSWER,
                amount,
                ..
            }
            | Effect::Subtract {
                variable: AT_ANSWER,
                amount,
                ..
            } = *effect
            {
                *effect = Effect::FlipBits {
                    variable: AT_ANSWER,
                    mask: amount,
                };
            }
        }
    }
    disc
}

#[test]
fn a_flag_flipped_with_its_control_is_taken_with_it() {
    // Taken apart, each control is one component with its own bit of the flags, as
    // the close-up's buttons flip that bit alone, so that a value of the control goes
    // with its flag; the close-ups are explored only at the looks play gives.
    let limits = Limits::NATIVE;
    let disc = game_with_flipped_panel(4);
    let program = program(&disc, &limits);
    let full = every_state(&disc);
    let options = component_options(&disc, &limits, &full).unwrap();
    let allocation = ld_compile::allocate(&disc, &limits).unwrap();
    let flags = allocation.field(AT_ANSWER).unwrap();
    for (place, control) in [CONTROL_A, CONTROL_B].into_iter().enumerate() {
        let field = allocation.field(control).unwrap();
        let bit = 1 << (flags.offset + place as u8);
        let component = options
            .components
            .iter()
            .find(|c| {
                c.bits[usize::from(field.gprm)] & field.mask() != 0
                    && c.scenes.as_ref().is_some_and(|s| s.contains(&SceneId(601)))
            })
            .unwrap();
        assert_eq!(
            component.bits[usize::from(field.gprm)] & field.mask(),
            field.mask()
        );
        assert_eq!(component.bits[usize::from(flags.gprm)] & flags.mask(), bit);
    }
    let every = check(&program, &full);
    assert!(every.passed(), "{:?}", every.findings);
    let (parts, extra) = by_components(&disc, &limits, &program, &every);
    assert_eq!(extra, BTreeSet::new());
    // The door opens.
    assert!(
        parts
            .paths
            .iter()
            .any(|p| program.menu(p.menu).unwrap().scene == SceneId(603))
    );
    // Added and subtracted, the flags are a component of their own.
    let disc = game_with_checked_panel(4);
    let options = component_options(&disc, &limits, &full).unwrap();
    assert!(options.components.iter().any(|c| {
        c.bits[usize::from(flags.gprm)] & flags.mask() == flags.mask()
            && c.bits.iter().filter(|&&b| b != 0).count() == 1
    }));
}

#[test]
fn flags_changed_away_from_their_controls_summarise_nothing() {
    // A button on the panel's card that clears the flags without the controls: they
    // no longer follow the controls, so the controls' areas do not hold.
    let mut disc = game_with_checked_panel(4);
    let panel = disc
        .scenes
        .iter_mut()
        .find(|s| s.id == SceneId(600))
        .unwrap();
    panel.buttons.push(button(
        3,
        vec![Effect::Set {
            variable: AT_ANSWER,
            value: 0,
        }],
        None,
        None,
    ));
    panel.buttons.sort_by_key(|b| b.id);
    let limits = Limits::NATIVE;
    let program = program(&disc, &limits);
    let full = every_state(&disc);
    let split = exploration_options(&disc, &limits, &full).unwrap();
    let parts = check(&program, &split);
    assert!(
        parts
            .findings
            .iter()
            .any(|f| f.kind() == FindingKind::DeadRead),
        "{:?}",
        parts.findings
    );
    let every = check(&program, &full);
    // Taken apart, each close-up's buttons are pressed only with the values that
    // reach its look: no other look is reached.
    let (_, extra) = by_components(&disc, &limits, &program, &every);
    assert_eq!(extra, BTreeSet::new());
    let pruned = compile_pruned(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &limits,
        &full,
    )
    .unwrap();
    assert_eq!(
        pruned_reaches_every_look(&pruned, &program, &every),
        BTreeSet::new()
    );
}

/// A counter of the island, kept for the whole game, which scene 101 reads with the
/// age's page: part of the island's shared state.
const MARKER: VariableId = VariableId(13);

/// [`game`] with a counter of `values` positions, turned on by one in scene 100 and
/// read in scene 101 with the age's page, and a walk of `length` scenes from scene 100
/// and back, from scene 700 on, none of which reads or changes anything: each leads to
/// the next and the one before, the first and last back to scene 100, and the middle
/// one to scene 101.
fn game_with_walk(length: u32, values: u16) -> Disc {
    let mut disc = game();
    let turn = vec![Effect::Add {
        variable: MARKER,
        amount: 1,
        at_end: AtEnd::Wrap,
    }];
    disc.scenes[0].buttons.extend([
        button(3, Vec::new(), Some(700), None),
        button(4, turn, None, None),
    ]);
    disc.scenes[1].variants.push(variant(
        Condition::And(vec![
            Condition::equals(MARKER, values - 1),
            Condition::equals(PAGE, 1),
        ]),
        114,
    ));
    for i in 0..length {
        let id = 700 + i;
        let next = if i + 1 == length { 100 } else { id + 1 };
        let back = if i == 0 { 100 } else { id - 1 };
        let mut buttons = vec![
            button(0, Vec::new(), Some(next), None),
            button(1, Vec::new(), Some(back), None),
        ];
        if i == length / 2 {
            buttons.push(button(2, Vec::new(), Some(101), None));
        }
        disc.scenes.push(scene(id, buttons, Vec::new()));
    }
    disc.variables.push(Variable {
        id: MARKER,
        values,
        initial: 0,
        life: Life::Game,
    });
    disc.checkpoints.as_mut().unwrap().regions[0]
        .scenes
        .extend((0..length).map(|i| SceneId(700 + i)));
    disc
}

#[test]
fn the_island_walks_are_explored_once_for_its_shared_state() {
    let limits = Limits::NATIVE;
    let length = 6;
    let states = |values: u16| {
        let disc = game_with_walk(length, values);
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        // The walk is a region of walks, whose frame holds the counter.
        let walks: Vec<_> = split.regions.iter().filter(|r| r.walks).collect();
        assert_eq!(walks.len(), 1);
        assert_eq!(
            walks[0].scenes,
            (0..length).map(|i| SceneId(700 + i)).collect()
        );
        let field = ld_compile::allocate(&disc, &limits)
            .unwrap()
            .field(MARKER)
            .copied()
            .unwrap();
        assert_ne!(walks[0].frame[usize::from(field.gprm)] & field.mask(), 0);
        let every = check(&program, &full);
        assert_eq!(
            by_components(&disc, &limits, &program, &every).1,
            BTreeSet::new()
        );
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
            assert_eq!(Some(state.registers.gprms), path.gprms);
        }
        // Without the region of walks, the walk's scenes are explored once for every
        // value of the island's shared state.
        let mut no_walks = split.clone();
        no_walks.regions.retain(|r| !r.walks);
        let without = check(&program, &no_walks);
        assert!(without.passed(), "{:?}", without.findings);
        assert_eq!(reached(&without), reached(&every));
        (parts.states, without.states, every.states)
    };
    let (few, few_without, few_every) = states(4);
    let (many, many_without, many_every) = states(8);
    println!(
        "taken apart: {few}, {many}; without the walks' region: {few_without}, \
         {many_without}; every state: {few_every}, {many_every}"
    );
    // Each value of the counter adds states on the scenes that read the island's state
    // and on the way into the walk, not on each of the walk's scenes.
    assert!(
        (many - few) * 2 < many_without - few_without,
        "{few} then {many} states, against {few_without} then {many_without}"
    );
}

#[test]
fn walks_left_into_a_puzzle_by_another_way_reach_what_every_state_reaches() {
    // The first puzzle's dial is turned in the door's scene, which play leaves only by
    // the scene beyond, a walk: play there holds a position of the dial that it then
    // takes back to the dial's scene through scene 102. The walks' entries are told
    // apart where their moves cannot lead to one another, so the exploration follows
    // it as play does.
    let disc = dial_in_door(game_with(&[PUZZLE_A]));
    let limits = Limits::NATIVE;
    let program = program(&disc, &limits);
    let full = every_state(&disc);
    let split = exploration_options(&disc, &limits, &full).unwrap();
    assert!(
        split
            .regions
            .iter()
            .any(|r| r.walks && r.scenes.contains(&SceneId(302)))
    );
    let every = check(&program, &full);
    // Taken apart, the dial is held for the whole game, and its every position
    // the door's scene gives is taken back to the dial's scene through scene
    // 102: that scene is also explored at the positions play cannot take there.
    // No play is found for them, and they are reported as unconfirmed.
    let (_, extra) = by_components(&disc, &limits, &program, &every);
    assert!(!extra.is_empty());
    assert_eq!(scenes(&program, &extra), BTreeSet::from([SceneId(300)]));
    let parts = check(&program, &split);
    assert!(every.passed(), "{:?}", every.findings);
    assert!(parts.passed(), "{:?}", parts.findings);
    assert_eq!(reached(&parts), reached(&every));
    let vm = Vm::new(&program);
    for path in &parts.paths {
        let state = vm.replay(&path.keys).unwrap().last().state;
        assert_eq!(state.menu, path.menu);
    }
}

/// A control of a panel of the age, which play resets on entering the panel, and a
/// lever of another part of the age, which play resets on entering that part: each
/// is kept only in its own scenes, so they share their place in the registers.
const PANEL_CONTROL: VariableId = VariableId(14);
const SHARED_LEVER: VariableId = VariableId(15);

/// [`game`] with a counter of `values` positions in the island's shared state, as in
/// [`game_with_walk`] but without the walk, and two parts of the age off scene 200: a
/// panel, scene 220, whose close-up, scene 221, turns a control of 4 positions and
/// shows it, and a lever in scene 230, which play takes to scene 231, which shows it.
/// The control is kept in scenes 220 and 221 and the lever in scenes 230 and 231.
fn game_with_shared_bits(values: u16) -> Disc {
    let mut disc = game();
    disc.scenes[0].buttons.push(button(
        3,
        vec![Effect::Add {
            variable: MARKER,
            amount: 1,
            at_end: AtEnd::Wrap,
        }],
        None,
        None,
    ));
    disc.scenes[1].variants.push(variant(
        Condition::And(vec![
            Condition::equals(MARKER, values - 1),
            Condition::equals(PAGE, 1),
        ]),
        114,
    ));
    disc.scenes[2].buttons.extend([
        button(3, Vec::new(), Some(220), None),
        button(4, Vec::new(), Some(230), None),
    ]);
    let turn = vec![Effect::Add {
        variable: PANEL_CONTROL,
        amount: 1,
        at_end: AtEnd::Wrap,
    }];
    disc.scenes.extend([
        scene(
            220,
            vec![
                button(0, Vec::new(), Some(200), None),
                button(1, Vec::new(), Some(221), None),
            ],
            Vec::new(),
        ),
        scene(
            221,
            vec![
                button(0, turn, None, None),
                button(1, Vec::new(), Some(220), None),
            ],
            (1..4)
                .map(|v| variant(Condition::equals(PANEL_CONTROL, v), 220 + v as u8))
                .collect(),
        ),
        scene(
            230,
            vec![
                button(0, toggle(SHARED_LEVER), None, None),
                button(1, Vec::new(), Some(200), None),
                button(2, Vec::new(), Some(231), None),
            ],
            Vec::new(),
        ),
        scene(
            231,
            vec![button(0, Vec::new(), Some(230), None)],
            vec![variant(Condition::equals(SHARED_LEVER, 1), 231)],
        ),
    ]);
    let age: Vec<SceneId> = [200, 201, 220, 221, 230, 231].map(SceneId).to_vec();
    for v in &mut disc.variables {
        if v.id == LEVER {
            v.life = Life::Local(age.clone());
        }
    }
    disc.variables.extend([
        Variable {
            id: MARKER,
            values,
            initial: 0,
            life: Life::Game,
        },
        Variable {
            id: PANEL_CONTROL,
            values: 4,
            initial: 0,
            life: Life::Local(vec![SceneId(220), SceneId(221)]),
        },
        Variable {
            id: SHARED_LEVER,
            values: 2,
            initial: 0,
            life: Life::Local(vec![SceneId(230), SceneId(231)]),
        },
    ]);
    disc.checkpoints.as_mut().unwrap().regions[1].scenes = age;
    disc
}

#[test]
fn bits_an_age_part_shares_with_a_panel_are_its_own_there() {
    let limits = Limits::NATIVE;
    let states = |values: u16, shared: bool| {
        let mut disc = game_with_shared_bits(values);
        if !shared {
            // Without the lever's part, nothing shares the control's bits.
            disc.scenes[2].buttons.pop();
        }
        let allocation = ld_compile::allocate(&disc, &limits).unwrap();
        let (control, lever) = (
            allocation.field(PANEL_CONTROL).copied().unwrap(),
            allocation.field(SHARED_LEVER).copied().unwrap(),
        );
        assert!(control.gprm == lever.gprm && control.mask() & lever.mask() != 0);
        let program = program(&disc, &limits);
        let full = every_state(&disc);
        let split = exploration_options(&disc, &limits, &full).unwrap();
        // The control is an area of its close-up, within the age.
        assert!(
            split
                .areas
                .iter()
                .any(|a| a.scenes == BTreeSet::from([SceneId(221)]))
        );
        let every = check(&program, &full);
        assert_eq!(
            by_components(&disc, &limits, &program, &every).1,
            BTreeSet::new()
        );
        let parts = check(&program, &split);
        assert!(every.passed(), "{:?}", every.findings);
        assert!(parts.passed(), "{:?}", parts.findings);
        assert_eq!(reached(&parts), reached(&every));
        let vm = Vm::new(&program);
        for path in &parts.paths {
            let state = vm.replay(&path.keys).unwrap().last().state;
            assert_eq!(state.menu, path.menu);
            assert_eq!(Some(state.registers.gprms), path.gprms);
        }
        (parts.states, every.states)
    };
    let (few, few_every) = states(4, true);
    let (many, many_every) = states(8, true);
    let (few_alone, _) = states(4, false);
    let (many_alone, _) = states(8, false);
    println!(
        "taken apart: {few}, {many}; without the lever's part: {few_alone}, {many_alone}; \
         every state: {few_every}, {many_every}"
    );
    // The lever's part adds its states once, not once for each value of the island's
    // shared state: the screens shown from it are a way there and back.
    assert_eq!(
        many - few,
        many_alone - few_alone,
        "{few} then {many} states"
    );
}

#[test]
fn a_dial_going_round_leaves_the_bit_above_its_field_alone() {
    // The panel's controls are each kept in their own close-up only: the first, of
    // ten positions, in four bits, and the second, of twenty, in the same bits and
    // the one above, which is dead in the first's close-up. Going round, the first
    // control steps past its last position and back by ten; it never reaches the bit
    // above its field, so its close-up reads nothing dead.
    let limits = Limits::NATIVE;
    let mut disc = game_with_panel(10);
    for v in &mut disc.variables {
        if v.id == CONTROL_A {
            v.life = Life::Local(vec![SceneId(601)]);
        } else if v.id == CONTROL_B {
            v.life = Life::Local(vec![SceneId(602)]);
            v.values = 20;
        }
    }
    let allocation = ld_compile::allocate(&disc, &limits).unwrap();
    let a = allocation.field(CONTROL_A).copied().unwrap();
    let b = allocation.field(CONTROL_B).copied().unwrap();
    let above = (a.mask() << 1) & !a.mask();
    assert_eq!(a.gprm, b.gprm);
    assert_eq!(b.mask() & (a.mask() | above), a.mask() | above);
    let options = component_options(&disc, &limits, &every_state(&disc)).unwrap();
    assert_ne!(options.dead[&SceneId(601)][usize::from(a.gprm)] & above, 0);
    let program = program(&disc, &limits);
    let every = check(&program, &every_state(&disc));
    assert!(every.passed(), "{:?}", every.findings);
    let (parts, extra) = by_components(&disc, &limits, &program, &every);
    assert!(
        parts
            .findings
            .iter()
            .all(|f| f.kind() != FindingKind::DeadRead)
    );
    assert_eq!(extra, BTreeSet::new());
}

/// A counter of progress, kept in save codes.
const PROGRESS: VariableId = VariableId(14);

#[test]
fn the_save_codes_screens_are_explored_once_for_each_save_point() {
    // A counter of progress of 16 values, kept in save codes and stepped in the first
    // scene of a walk whose scenes share a save point: from each, the pause
    // menu shows a code of each value. Taken apart, the code's screens are explored
    // with every value that reaches them, once for each save point rather than once
    // for each scene play was last in, so each scene of the walk adds fewer states
    // than the counter has values.
    let limits = Limits::NATIVE;
    let values = 16;
    let states = |length: u32| {
        let mut disc = game_with_walk(length, 2);
        let first = disc
            .scenes
            .iter_mut()
            .find(|s| s.id == SceneId(700))
            .unwrap();
        first.buttons.push(button(
            2,
            vec![Effect::Add {
                variable: PROGRESS,
                amount: 1,
                at_end: AtEnd::Wrap,
            }],
            None,
            None,
        ));
        disc.variables.push(Variable {
            id: PROGRESS,
            values,
            initial: 0,
            life: Life::Progress,
        });
        let program = program(&disc, &limits);
        let every = check(&program, &every_state(&disc));
        assert!(every.passed(), "{:?}", every.findings);
        let (parts, extra) = by_components(&disc, &limits, &program, &every);
        assert_eq!(extra, BTreeSet::new());
        // Every screen of the code that play shows is reached, and play is found for
        // it.
        let code = |r: &Report| -> BTreeSet<MenuRef> {
            r.paths
                .iter()
                .filter(|p| {
                    (0..SceneId::SAVE_CODE_SYMBOLS).any(|t| SceneId::save_code(t) == p.scene)
                })
                .map(|p| p.menu)
                .collect()
        };
        let shown = code(&every);
        assert!(shown.len() > usize::from(values));
        assert_eq!(code(&parts), shown);
        assert!(
            parts
                .paths
                .iter()
                .filter(|p| shown.contains(&p.menu))
                .all(|p| !p.unconfirmed)
        );
        parts.states
    };
    let (few, many) = (states(4), states(12));
    println!("taken apart: {few} states with a walk of 4, {many} with 12");
    assert!(many - few < 8 * usize::from(values), "{few} then {many}");
}
