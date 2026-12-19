//! The reachability checks on hand-made compiled discs: one disc for each kind of
//! finding, and the shortest paths of a compiled synthetic disc against snapshots.

use std::collections::BTreeSet;

use ld_compile::{
    AdjacencyOverrides, Command, CompiledDisc, Limits, Menu, MenuButton, MenuRef, RemoteKeys,
    Titleset, compile,
};
use ld_ir::{
    Action, Button, ButtonHint, ButtonId, ContentHash, Disc, MediaKind, MediaRef, Scene, SceneId,
    SourceRect, SourceSize, VideoStandard,
};
use ld_media::OutputRect;
use ld_vm::{Fault, Finding, FindingKind, Key, Link, Options, Origin, Registers, State, Vm, check};

fn at(titleset: u32, menu: u32) -> MenuRef {
    MenuRef { titleset, menu }
}

fn jump(to: MenuRef) -> Command {
    Command::JumpMenu(to)
}

/// A button with its arrow links `[up, down, left, right]` that jumps to `to`.
fn button(number: u32, links: [u32; 4], to: MenuRef) -> MenuButton {
    let [up, down, left, right] = links;
    MenuButton {
        number,
        source: ButtonId(number),
        rect: OutputRect {
            left: 0,
            top: 0,
            right: 16,
            bottom: 16,
        },
        up,
        down,
        left,
        right,
        before: Vec::new(),
        command: jump(to),
    }
}

/// A button whose arrow keys all stay on it.
fn lone(number: u32, to: MenuRef) -> MenuButton {
    button(number, [number; 4], to)
}

fn menu(scene: u32, buttons: Vec<MenuButton>) -> Menu {
    Menu {
        scene: SceneId(scene),
        still: Some(MediaRef {
            hash: ContentHash([0; 32]),
            kind: MediaKind::Still,
        }),
        default_button: 1,
        buttons,
        pre: Vec::new(),
        post: Vec::new(),
        clips: Vec::new(),
        sound: None,
    }
}

/// A disc of the given titlesets that starts at menu 1 of titleset 1, with the Title
/// and Menu keys going back there.
fn disc(titlesets: Vec<Vec<Menu>>) -> CompiledDisc {
    let start = jump(at(1, 1));
    CompiledDisc {
        standard: VideoStandard::Pal,
        first_play: vec![start],
        remote: RemoteKeys {
            title: Some(start),
            menu: Some(start),
            r#return: None,
        },
        titlesets: titlesets
            .into_iter()
            .map(|menus| Titleset { menus })
            .collect(),
        gprms_used: Vec::new(),
        screens: Vec::new(),
    }
}

/// Two menus in two titlesets, each with one button to the other.
fn pair() -> CompiledDisc {
    disc(vec![
        vec![menu(1, vec![lone(1, at(2, 1))])],
        vec![menu(2, vec![lone(1, at(1, 1))])],
    ])
}

fn findings(disc: &CompiledDisc) -> Vec<Finding> {
    check(disc, &Options::default()).findings
}

#[test]
fn keys_move_the_selection_and_jump() {
    let d = disc(vec![vec![
        menu(
            1,
            vec![
                button(1, [1, 2, 1, 1], at(1, 2)),
                button(2, [1, 2, 2, 2], at(1, 1)),
            ],
        ),
        menu(2, vec![lone(1, at(1, 1))]),
    ]]);
    let vm = Vm::new(&d);
    let start = vm.start().unwrap();
    assert_eq!(
        start,
        State {
            menu: at(1, 1),
            button: 1,
            registers: Registers::default(),
        }
    );
    let down = vm.press(start, Key::Down).unwrap();
    assert_eq!(down.button, 2);
    assert_eq!(vm.press(down, Key::Up).unwrap(), start);
    assert_eq!(vm.press(down, Key::Left).unwrap(), down);
    let second = vm.press(start, Key::Enter).unwrap();
    assert_eq!(
        second,
        State {
            menu: at(1, 2),
            button: 1,
            registers: Registers::default(),
        }
    );
    assert_eq!(vm.press(second, Key::Title).unwrap(), start);
    assert_eq!(vm.press(second, Key::Menu).unwrap(), start);
    assert_eq!(vm.press(second, Key::Return).unwrap(), second);
}

#[test]
fn a_menu_without_buttons_answers_only_the_remote_keys() {
    let d = disc(vec![vec![
        menu(1, vec![lone(1, at(1, 2))]),
        menu(2, Vec::new()),
    ]]);
    let vm = Vm::new(&d);
    let end = vm.press(vm.start().unwrap(), Key::Enter).unwrap();
    assert_eq!(
        end,
        State {
            menu: at(1, 2),
            button: 0,
            registers: Registers::default(),
        }
    );
    for key in [
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Enter,
        Key::Return,
    ] {
        assert_eq!(vm.press(end, key).unwrap(), end);
    }
    assert_eq!(vm.press(end, Key::Title).unwrap(), vm.start().unwrap());
}

#[test]
fn pre_commands_jump_before_the_menu_is_shown() {
    let mut d = disc(vec![vec![
        menu(1, vec![lone(1, at(1, 2))]),
        menu(2, vec![lone(1, at(1, 1))]),
        menu(3, vec![lone(1, at(1, 1))]),
    ]]);
    d.titlesets[0].menus[1].pre = vec![jump(at(1, 3))];
    let vm = Vm::new(&d);
    assert_eq!(
        vm.enter(Registers::default(), at(1, 2)).unwrap().menu,
        at(1, 3)
    );
}

#[test]
fn a_good_disc_has_no_findings() {
    let d = pair();
    let report = check(&d, &Options::default());
    assert!(report.passed(), "{:?}", report.findings);
    assert!(report.allowed.is_empty());
    assert_eq!(report.start, Some(at(1, 1)));
    let keys: Vec<_> = report.paths.iter().map(|p| p.keys.clone()).collect();
    assert_eq!(keys, [vec![], vec![Key::Enter]]);
}

#[test]
fn no_first_play_jump_is_no_start() {
    let mut d = pair();
    d.first_play.clear();
    let report = check(&d, &Options::default());
    assert_eq!(report.start, None);
    assert!(report.paths.is_empty());
    assert_eq!(
        report.findings,
        [
            Finding::NoStart,
            Finding::UnreachableMenu {
                menu: at(1, 1),
                scene: SceneId(1)
            },
            Finding::UnreachableMenu {
                menu: at(2, 1),
                scene: SceneId(2)
            },
        ]
    );
    assert_eq!(Vm::new(&d).start(), Err(Fault::NoStart));
}

#[test]
fn a_jump_to_a_missing_menu_is_a_dangling_command() {
    let mut d = pair();
    d.titlesets[1].menus[0].buttons[0].command = jump(at(2, 2));
    d.remote.r#return = Some(jump(at(3, 1)));
    d.titlesets[0].menus[0].post = vec![jump(at(1, 0))];
    assert_eq!(
        findings(&d),
        [
            Finding::DanglingCommand {
                from: Origin::Remote { key: Key::Return },
                target: at(3, 1)
            },
            Finding::DanglingCommand {
                from: Origin::Post { menu: at(1, 1) },
                target: at(1, 0)
            },
            Finding::DanglingCommand {
                from: Origin::Button {
                    menu: at(2, 1),
                    button: 1
                },
                target: at(2, 2)
            },
            Finding::NoWayOut {
                menu: at(2, 1),
                scene: SceneId(2)
            },
        ]
    );
    let vm = Vm::new(&d);
    let second = vm.enter(Registers::default(), at(2, 1)).unwrap();
    assert_eq!(
        vm.press(second, Key::Enter),
        Err(Fault::NoSuchMenu(at(2, 2)))
    );
}

#[test]
fn a_link_to_a_missing_button_is_reported() {
    let mut d = pair();
    d.titlesets[0].menus[0].buttons[0].right = 4;
    d.titlesets[1].menus[0].default_button = 3;
    assert_eq!(
        findings(&d),
        [
            Finding::MissingButton {
                menu: at(1, 1),
                scene: SceneId(1),
                from: Link::Arrow {
                    button: 1,
                    key: Key::Right
                },
                number: 4
            },
            Finding::MissingButton {
                menu: at(2, 1),
                scene: SceneId(2),
                from: Link::Default,
                number: 3
            },
            Finding::UnreachableMenu {
                menu: at(2, 1),
                scene: SceneId(2)
            },
            Finding::NoWayOut {
                menu: at(1, 1),
                scene: SceneId(1)
            },
        ]
    );
}

#[test]
fn pre_commands_that_jump_in_a_circle_are_a_jump_loop() {
    let mut d = disc(vec![vec![
        menu(1, vec![lone(1, at(1, 2))]),
        menu(2, vec![lone(1, at(1, 1))]),
        menu(3, vec![lone(1, at(1, 1))]),
    ]]);
    d.titlesets[0].menus[1].pre = vec![jump(at(1, 3))];
    d.titlesets[0].menus[2].pre = vec![jump(at(1, 2))];
    assert_eq!(
        Vm::new(&d).enter(Registers::default(), at(1, 2)),
        Err(Fault::JumpLoop(at(1, 2)))
    );
    let jump_loop = |m, s| Finding::JumpLoop {
        menu: at(1, m),
        scene: SceneId(s),
    };
    let unreachable = |m, s| Finding::UnreachableMenu {
        menu: at(1, m),
        scene: SceneId(s),
    };
    assert_eq!(
        findings(&d),
        [
            jump_loop(2, 2),
            jump_loop(3, 3),
            unreachable(2, 2),
            unreachable(3, 3),
            Finding::NoWayOut {
                menu: at(1, 1),
                scene: SceneId(1)
            },
        ]
    );
}

#[test]
fn a_menu_no_key_leads_to_is_unreachable() {
    let mut d = pair();
    d.titlesets[1].menus.push(menu(3, vec![lone(1, at(1, 1))]));
    assert_eq!(
        findings(&d),
        [Finding::UnreachableMenu {
            menu: at(2, 2),
            scene: SceneId(3)
        }]
    );
}

#[test]
fn a_button_the_arrows_never_select_is_unreachable() {
    let mut d = pair();
    d.titlesets[0].menus[0].buttons.push(lone(2, at(2, 1)));
    assert_eq!(
        findings(&d),
        [Finding::UnreachableButton {
            menu: at(1, 1),
            scene: SceneId(1),
            button: 2
        }]
    );
}

#[test]
fn a_menu_whose_buttons_lead_back_to_itself_has_no_way_out() {
    let mut d = pair();
    d.titlesets[1].menus[0].buttons[0].command = jump(at(2, 1));
    d.titlesets[1].menus.push(menu(3, Vec::new()));
    d.titlesets[1].menus[0]
        .buttons
        .push(button(2, [2, 2, 1, 2], at(2, 2)));
    d.titlesets[1].menus[0].buttons[0].right = 2;
    // Button 2 now leads to the menu without buttons, which has no way out either.
    let no_way_out = |m, s| Finding::NoWayOut {
        menu: at(2, m),
        scene: SceneId(s),
    };
    assert_eq!(findings(&d), [no_way_out(2, 3)]);

    // Without the link to button 2, menu 1 of titleset 2 only leads back to itself.
    d.titlesets[1].menus[0].buttons[0].right = 1;
    d.titlesets[1].menus[0].buttons[1].left = 2;
    assert_eq!(
        findings(&d),
        [
            Finding::UnreachableMenu {
                menu: at(2, 2),
                scene: SceneId(3)
            },
            Finding::UnreachableButton {
                menu: at(2, 1),
                scene: SceneId(2),
                button: 2
            },
            no_way_out(1, 2),
            no_way_out(2, 3),
        ]
    );
}

#[test]
fn end_screens_need_no_way_out() {
    let d = disc(vec![vec![
        menu(1, vec![lone(1, at(1, 2))]),
        menu(2, Vec::new()),
    ]]);
    assert_eq!(
        findings(&d),
        [Finding::NoWayOut {
            menu: at(1, 2),
            scene: SceneId(2)
        }]
    );
    let options = Options {
        end_screens: BTreeSet::from([SceneId(2)]),
        ..Options::default()
    };
    let report = check(&d, &options);
    assert!(report.passed());
    assert!(report.allowed.is_empty());
}

#[test]
fn allowed_kinds_are_reported_apart() {
    let mut d = pair();
    d.titlesets[0].menus[0].buttons.push(lone(2, at(2, 1)));
    let options = Options {
        allow: BTreeSet::from([FindingKind::UnreachableButton]),
        ..Options::default()
    };
    let report = check(&d, &options);
    assert!(report.passed());
    assert_eq!(
        report.allowed,
        [Finding::UnreachableButton {
            menu: at(1, 1),
            scene: SceneId(1),
            button: 2
        }]
    );
}

#[test]
fn finding_kinds_parse_from_their_names() {
    for kind in FindingKind::ALL {
        assert_eq!(kind.name().parse::<FindingKind>(), Ok(kind));
    }
    assert!("unreachable".parse::<FindingKind>().is_err());
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> SourceRect {
    SourceRect {
        left,
        top,
        right,
        bottom,
    }
}

fn ir_button(id: u32, rect: SourceRect, to: u32, hint: ButtonHint) -> Button {
    Button {
        id: ButtonId(id),
        rect,
        action: Action::go_to(SceneId(to)),
        hint,
        when: None,
    }
}

fn ir_scene(id: u32, buttons: Vec<Button>) -> Scene {
    Scene {
        variants: Vec::new(),
        on_enter: Vec::new(),
        id: SceneId(id),
        still: MediaRef {
            hash: ContentHash([id.to_le_bytes()[0]; 32]),
            kind: MediaKind::Still,
        },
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

/// Four scenes, compiled into titlesets of at most two menus: a fork at the entry with
/// two ways into a corridor and one onto a dock, the corridor, the dock, and a lookout
/// reached only from the dock.
fn four_scenes() -> CompiledDisc {
    let disc = Disc {
        variables: Vec::new(),
        scenes: vec![
            ir_scene(
                10,
                vec![
                    ir_button(0, rect(0, 0, 100, 333), 20, ButtonHint::Left),
                    ir_button(1, rect(200, 100, 344, 233), 20, ButtonHint::Forward),
                    ir_button(2, rect(444, 0, 544, 333), 30, ButtonHint::Right),
                ],
            ),
            ir_scene(
                20,
                vec![
                    ir_button(0, rect(200, 100, 344, 233), 30, ButtonHint::Forward),
                    ir_button(1, rect(0, 283, 544, 333), 10, ButtonHint::Other),
                ],
            ),
            ir_scene(
                30,
                vec![ir_button(0, rect(0, 0, 544, 333), 40, ButtonHint::Use)],
            ),
            ir_scene(
                40,
                vec![ir_button(
                    0,
                    rect(200, 100, 344, 233),
                    10,
                    ButtonHint::Forward,
                )],
            ),
        ],
        entry: SceneId(10),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    let limits = Limits {
        menus_per_titleset: 2,
        ..Limits::DVDAUTHOR
    };
    compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Ntsc,
        &limits,
    )
    .unwrap()
}

#[test]
fn shortest_paths_match_the_snapshots() {
    let report = check(&four_scenes(), &Options::default());
    assert!(report.passed(), "{:?}", report.findings);
    assert_eq!(report.to_json(), include_str!("snapshots/four-scenes.json"));
    assert_eq!(
        report.paths_text(),
        include_str!("snapshots/four-scenes.txt")
    );
}

#[test]
fn more_menus_than_dvdauthor_can_address_pass_under_the_native_limits() {
    // 10,000 scenes in a ring, each also with a button far round it: more than the
    // 9,702 that 99 titlesets of 98 hold.
    let scenes = 10_000;
    let disc = Disc {
        variables: Vec::new(),
        scenes: (1..=scenes)
            .map(|id| {
                let next = id % scenes + 1;
                let previous = (id + scenes - 2) % scenes + 1;
                let far = id * 37 % scenes + 1;
                ir_scene(
                    id,
                    vec![
                        ir_button(0, rect(0, 0, 181, 333), previous, ButtonHint::Left),
                        ir_button(1, rect(181, 0, 363, 333), far, ButtonHint::Use),
                        ir_button(2, rect(363, 0, 544, 333), next, ButtonHint::Right),
                    ],
                )
            })
            .collect(),
        entry: SceneId(1),
        checkpoints: None,
        pages: None,
        opening: Vec::new(),
    };
    let compile_with = |limits: &Limits| {
        compile(
            &disc,
            &AdjacencyOverrides::default(),
            VideoStandard::Pal,
            limits,
        )
    };
    assert!(compile_with(&Limits::DVDAUTHOR).is_err());
    let program = compile_with(&Limits::NATIVE).unwrap();
    assert_eq!(program.titlesets.len(), 10);
    let report = check(&program, &Options::default());
    assert!(report.passed(), "{:?}", report.findings);
    assert_eq!(report.paths.len(), 10_000);
}
