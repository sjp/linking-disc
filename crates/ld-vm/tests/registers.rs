//! Register arithmetic and compare-and-skip blocks on hand-made compiled discs, against
//! register values worked out by hand, and the findings they give.

use ld_compile::{
    Command, CompiledDisc, Menu, MenuButton, MenuRef, Operand, RemoteKeys, Set, SetOp, Test,
    Titleset,
};
use ld_ir::{ButtonId, Comparison, ContentHash, MediaKind, MediaRef, SceneId, VideoStandard};
use ld_media::OutputRect;
use ld_vm::{
    DEFAULT_MAX_STATES, Fault, Finding, Key, Options, Origin, Registers, Vm, check, parse_keys,
};

fn at(menu: u32) -> MenuRef {
    MenuRef { titleset: 1, menu }
}

fn set(gprm: u8, op: SetOp, value: u16) -> Command {
    Command::Set(Set {
        gprm,
        op,
        operand: Operand::Constant(value),
    })
}

fn set_from(gprm: u8, op: SetOp, from: u8) -> Command {
    Command::Set(Set {
        gprm,
        op,
        operand: Operand::Gprm(from),
    })
}

fn when(gprm: u8, compare: Comparison, value: u16, then: u16) -> Command {
    Command::If {
        test: Test {
            gprm,
            compare,
            value,
        },
        then,
    }
}

fn still() -> Option<MediaRef> {
    Some(MediaRef {
        hash: ContentHash([0; 32]),
        kind: MediaKind::Still,
    })
}

fn button(number: u32, before: Vec<Command>, command: Command) -> MenuButton {
    MenuButton {
        number,
        source: ButtonId(number),
        rect: OutputRect {
            left: 0,
            top: 0,
            right: 16,
            bottom: 16,
        },
        up: number,
        down: number,
        left: number,
        right: number,
        before,
        command,
    }
}

fn menu(scene: u32, buttons: Vec<MenuButton>) -> Menu {
    Menu {
        scene: SceneId(scene),
        still: still(),
        default_button: 1,
        buttons,
        pre: Vec::new(),
        post: Vec::new(),
        clips: Vec::new(),
        sound: None,
    }
}

/// A chain of commands only.
fn chain(scene: u32, pre: Vec<Command>) -> Menu {
    Menu {
        still: None,
        default_button: 0,
        pre,
        ..menu(scene, Vec::new())
    }
}

/// A disc of one titleset whose first play runs `first_play` and then shows menu 1,
/// keeping game state in `gprms` (with the program's `g0`–`g3`).
fn disc(first_play: Vec<Command>, menus: Vec<Menu>, gprms: &[u8]) -> CompiledDisc {
    let mut first = first_play;
    first.push(Command::JumpMenu(at(1)));
    let mut gprms_used = if gprms.is_empty() {
        Vec::new()
    } else {
        vec![0, 1, 2, 3]
    };
    gprms_used.extend_from_slice(gprms);
    CompiledDisc {
        standard: VideoStandard::Pal,
        first_play: first,
        remote: RemoteKeys {
            title: Some(Command::JumpMenu(at(1))),
            menu: None,
            r#return: None,
        },
        titlesets: vec![Titleset { menus }],
        gprms_used,
        screens: Vec::new(),
    }
}

/// The checks with scene 1 an end screen, so that [`home`] needs no way out.
fn home_options() -> Options {
    Options {
        end_screens: [SceneId(1)].into(),
        ..Options::default()
    }
}

/// A menu with one button back to itself.
fn home() -> Menu {
    menu(1, vec![button(1, Vec::new(), Command::JumpMenu(at(1)))])
}

/// The registers after first play runs `commands` on registers holding `start`.
fn after(start: &[(u8, u16)], commands: &[Command]) -> [u16; 16] {
    let mut first: Vec<Command> = start
        .iter()
        .map(|&(g, value)| set(g, SetOp::Mov, value))
        .collect();
    first.extend_from_slice(commands);
    let d = disc(first, vec![home()], &[3, 4, 5]);
    Vm::new(&d).start().unwrap().registers.gprms
}

/// The value of `gprm` after `commands` run on registers holding `start`.
fn value(start: &[(u8, u16)], commands: &[Command], gprm: u8) -> u16 {
    after(start, commands)[usize::from(gprm)]
}

#[test]
fn moves_and_swaps() {
    assert_eq!(value(&[], &[set(3, SetOp::Mov, 0x1234)], 3), 0x1234);
    assert_eq!(
        value(&[(4, 77)], &[set_from(3, SetOp::Mov, 4)], 3),
        77,
        "a move from a register"
    );
    let g = after(&[(3, 5), (4, 9)], &[set_from(3, SetOp::Swap, 4)]);
    assert_eq!((g[3], g[4]), (9, 5));
    assert_eq!(
        value(&[(3, 5)], &[set(3, SetOp::Swap, 40)], 3),
        40,
        "a swap with a constant sets the register to it"
    );
}

#[test]
fn addition_and_subtraction_stop_at_the_ends_of_the_range() {
    assert_eq!(value(&[(3, 1000)], &[set(3, SetOp::Add, 234)], 3), 1234);
    assert_eq!(
        value(&[(3, 0xfff0)], &[set(3, SetOp::Add, 0x0f)], 3),
        0xffff
    );
    assert_eq!(
        value(&[(3, 0xfff0)], &[set(3, SetOp::Add, 0x20)], 3),
        0xffff
    );
    assert_eq!(
        value(
            &[(3, 0xffff), (4, 0xffff)],
            &[set_from(3, SetOp::Add, 4)],
            3
        ),
        0xffff
    );
    assert_eq!(value(&[(3, 1234)], &[set(3, SetOp::Sub, 234)], 3), 1000);
    assert_eq!(value(&[(3, 5)], &[set(3, SetOp::Sub, 5)], 3), 0);
    assert_eq!(value(&[(3, 5)], &[set(3, SetOp::Sub, 7)], 3), 0);
    assert_eq!(value(&[(3, 0)], &[set(3, SetOp::Sub, 0xffff)], 3), 0);
}

#[test]
fn multiplication_stops_at_0xffff() {
    assert_eq!(value(&[(3, 300)], &[set(3, SetOp::Mul, 200)], 3), 60_000);
    assert_eq!(value(&[(3, 0x0fff)], &[set(3, SetOp::Mul, 16)], 3), 0xfff0);
    assert_eq!(value(&[(3, 300)], &[set(3, SetOp::Mul, 300)], 3), 0xffff);
    assert_eq!(value(&[(3, 0x8000)], &[set(3, SetOp::Mul, 2)], 3), 0xffff);
    assert_eq!(value(&[(3, 0x8000)], &[set(3, SetOp::Mul, 0)], 3), 0);
}

#[test]
fn division_and_remainder_round_down_and_give_0xffff_by_0() {
    assert_eq!(value(&[(3, 17)], &[set(3, SetOp::Div, 5)], 3), 3);
    assert_eq!(value(&[(3, 17)], &[set(3, SetOp::Mod, 5)], 3), 2);
    assert_eq!(value(&[(3, 4)], &[set(3, SetOp::Div, 5)], 3), 0);
    assert_eq!(value(&[(3, 0xfff8)], &[set(3, SetOp::Div, 8)], 3), 0x1fff);
    assert_eq!(value(&[(3, 17)], &[set(3, SetOp::Div, 0)], 3), 0xffff);
    assert_eq!(value(&[(3, 17)], &[set(3, SetOp::Mod, 0)], 3), 0xffff);
    assert_eq!(value(&[(3, 0)], &[set(3, SetOp::Div, 0)], 3), 0xffff);
    assert_eq!(
        value(&[(3, 17), (4, 0)], &[set_from(3, SetOp::Mod, 4)], 3),
        0xffff
    );
}

#[test]
fn bitwise_operations() {
    assert_eq!(
        value(&[(3, 0b1100)], &[set(3, SetOp::And, 0b1010)], 3),
        0b1000
    );
    assert_eq!(
        value(&[(3, 0b1100)], &[set(3, SetOp::Or, 0b1010)], 3),
        0b1110
    );
    assert_eq!(
        value(&[(3, 0b1100)], &[set(3, SetOp::Xor, 0b1010)], 3),
        0b0110
    );
    assert_eq!(value(&[(3, 0xffff)], &[set(3, SetOp::Xor, 0xffff)], 3), 0);
}

#[test]
fn a_test_that_fails_skips_the_commands_it_guards() {
    let cases = [
        (Comparison::Eq, [false, true, false]),
        (Comparison::Ne, [true, false, true]),
        (Comparison::Lt, [true, false, false]),
        (Comparison::Le, [true, true, false]),
        (Comparison::Gt, [false, false, true]),
        (Comparison::Ge, [false, true, true]),
    ];
    for (compare, holds) in cases {
        for (x, holds) in [4, 5, 6].into_iter().zip(holds) {
            // g4 counts the guarded commands run; g5 the one after them.
            let g = after(
                &[(3, x), (4, 0), (5, 0)],
                &[
                    when(3, compare, 5, 2),
                    set(4, SetOp::Add, 1),
                    set(4, SetOp::Add, 1),
                    set(5, SetOp::Add, 1),
                ],
            );
            let ran = if holds { 2 } else { 0 };
            assert_eq!((g[4], g[5]), (ran, 1), "{x} {compare:?} 5");
        }
    }
}

#[test]
fn a_test_that_guards_past_the_end_skips_what_is_left() {
    let menus = vec![
        home(),
        menu(
            2,
            vec![button(
                1,
                Vec::new(),
                // The jump to menu 2 is the only command the test guards.
                Command::JumpMenu(at(2)),
            )],
        ),
    ];
    let mut d = disc(vec![set(3, SetOp::Mov, 1)], menus, &[3]);
    d.first_play = vec![
        set(3, SetOp::Mov, 1),
        when(3, Comparison::Eq, 0, 9),
        Command::JumpMenu(at(2)),
    ];
    assert_eq!(Vm::new(&d).start(), Err(Fault::NoStart));
    d.first_play.push(Command::JumpMenu(at(1)));
    d.first_play[1] = when(3, Comparison::Eq, 1, 9);
    assert_eq!(Vm::new(&d).start().unwrap().menu, at(2));
}

#[test]
fn a_button_without_a_jump_changes_the_registers_and_stays() {
    let d = disc(
        Vec::new(),
        vec![menu(
            1,
            vec![button(
                1,
                vec![set(4, SetOp::Add, 1)],
                set(5, SetOp::Add, 2),
            )],
        )],
        &[4, 5],
    );
    let vm = Vm::new(&d);
    let start = vm.start().unwrap();
    let pressed = vm.press(start, Key::Enter).unwrap();
    assert_eq!((pressed.menu, pressed.button), (at(1), 1));
    assert_eq!(&pressed.registers.gprms[4..6], [1, 2]);
    // Each press counts on, until g4 and g5 stop at 0xffff.
    let report = check(&d, &home_options());
    let overflow = |command, gprm| Finding::Overflow {
        from: Origin::Button {
            menu: at(1),
            button: 1,
        },
        command,
        gprm,
    };
    assert_eq!(report.findings, [overflow(1, 4), overflow(2, 5)]);
    assert_eq!(report.states, 0x10000);
    assert!(report.states < DEFAULT_MAX_STATES);
}

#[test]
fn pre_commands_pick_a_menu_by_the_registers() {
    // Menu 1's button flips g4 and enters chain 2, which shows menu 3 or menu 4.
    let pick = chain(
        2,
        vec![
            when(4, Comparison::Eq, 1, 1),
            Command::JumpMenu(at(3)),
            Command::JumpMenu(at(4)),
        ],
    );
    let back = |scene| menu(scene, vec![button(1, Vec::new(), Command::JumpMenu(at(1)))]);
    let d = disc(
        Vec::new(),
        vec![
            menu(
                1,
                vec![button(
                    1,
                    vec![set(4, SetOp::Xor, 1)],
                    Command::JumpMenu(at(2)),
                )],
            ),
            pick,
            back(2),
            back(2),
        ],
        &[4],
    );
    let vm = Vm::new(&d);
    let trace = vm.run("Enter  # up\nEnter Enter\n").unwrap();
    let menus: Vec<u32> = trace.steps.iter().map(|s| s.state.menu.menu).collect();
    assert_eq!(menus, [1, 3, 1, 4]);
    assert_eq!(trace.last().state.registers.gprms[4], 0);
    assert_eq!(
        trace.to_text(),
        "(first play): titleset 1 menu 1 (scene 1) button 1\n\
         Enter: titleset 1 menu 3 (scene 2) button 1\n\
         Enter: titleset 1 menu 1 (scene 1) button 1\n\
         Enter: titleset 1 menu 4 (scene 2) button 1\n"
    );
    let report = check(&d, &Options::default());
    assert!(report.passed(), "{:?}", report.findings);
    assert_eq!(report.states, 4);
    assert_eq!(
        report.paths_text(),
        "titleset 1 menu 1 (scene 1): (first play)\n\
         titleset 1 menu 3 (scene 2): Enter\n\
         titleset 1 menu 4 (scene 2): Enter Enter Enter\n"
    );
    assert_eq!(report.paths[2].gprms.unwrap()[3], 0);
}

#[test]
fn a_chain_may_come_back_to_itself_with_other_registers() {
    // Chain 2 counts g4 up to 3 before it shows menu 1.
    let count = chain(
        2,
        vec![
            set(4, SetOp::Add, 1),
            when(4, Comparison::Lt, 3, 1),
            Command::JumpMenu(at(2)),
            Command::JumpMenu(at(1)),
        ],
    );
    let mut d = disc(Vec::new(), vec![home(), count], &[4]);
    d.first_play = vec![Command::JumpMenu(at(2))];
    let vm = Vm::new(&d);
    assert_eq!(vm.start().unwrap().registers.gprms[4], 3);
    assert!(check(&d, &home_options()).passed());

    // Without the count, the chain jumps to itself with the same registers.
    d.titlesets[0].menus[1].pre.remove(0);
    assert_eq!(vm_start(&d), Err(Fault::JumpLoop(at(2))));
    let findings = check(&d, &Options::default()).findings;
    assert!(findings.contains(&Finding::JumpLoop {
        menu: at(2),
        scene: SceneId(2)
    }));
}

fn vm_start(d: &CompiledDisc) -> Result<ld_vm::State, Fault> {
    Vm::new(d).start()
}

#[test]
fn a_chain_that_runs_past_its_end_is_reported() {
    let mut d = disc(
        Vec::new(),
        vec![
            menu(1, vec![button(1, Vec::new(), Command::JumpMenu(at(2)))]),
            chain(
                2,
                vec![when(4, Comparison::Eq, 1, 1), Command::JumpMenu(at(3))],
            ),
            menu(3, vec![button(1, Vec::new(), Command::JumpMenu(at(1)))]),
        ],
        &[4],
    );
    let vm = Vm::new(&d);
    let start = vm.start().unwrap();
    assert_eq!(vm.press(start, Key::Enter), Err(Fault::NoStill(at(2))));
    assert_eq!(
        check(&d, &Options::default()).findings,
        [
            Finding::UnreachableMenu {
                menu: at(3),
                scene: SceneId(3)
            },
            Finding::NoWayOut {
                menu: at(1),
                scene: SceneId(1)
            },
            Finding::RunsPastEnd {
                menu: at(2),
                scene: SceneId(2)
            },
        ]
    );
    // With g4 at 1 the chain goes on.
    d.first_play.insert(0, set(4, SetOp::Mov, 1));
    assert!(check(&d, &Options::default()).passed());
}

#[test]
fn reads_of_registers_the_program_never_wrote_are_reported() {
    // g1 is scratch, so not written at the start; g4 holds game state, which starts
    // at 0 by design; g8 is not one of the program's registers.
    let d = disc(
        vec![
            set_from(5, SetOp::Mov, 4),
            set(2, SetOp::Add, 1),
            set_from(5, SetOp::Mov, 2),
            when(8, Comparison::Eq, 0, 0),
            set(6, SetOp::Mov, 1),
            set_from(6, SetOp::Swap, 7),
            set_from(5, SetOp::Add, 7),
        ],
        vec![home()],
        &[4, 5, 6],
    );
    let read = |command, gprm| Finding::UnwrittenRead {
        from: Origin::FirstPlay,
        command,
        gprm,
    };
    // The swap reads g7 and makes it written.
    assert_eq!(
        check(&d, &home_options()).findings,
        [read(2, 2), read(4, 8), read(6, 7)]
    );
}

#[test]
fn arithmetic_that_leaves_the_range_is_reported() {
    let d = disc(
        Vec::new(),
        vec![menu(
            1,
            vec![button(
                1,
                vec![
                    set(4, SetOp::Sub, 1),
                    set(5, SetOp::Mov, 0x8000),
                    set(5, SetOp::Mul, 2),
                    set(6, SetOp::Div, 1),
                    set(6, SetOp::Mod, 0),
                ],
                Command::JumpMenu(at(1)),
            )],
        )],
        &[4, 5, 6],
    );
    let overflow = |command, gprm| Finding::Overflow {
        from: Origin::Button {
            menu: at(1),
            button: 1,
        },
        command,
        gprm,
    };
    assert_eq!(
        check(&d, &home_options()).findings,
        [overflow(1, 4), overflow(3, 5), overflow(5, 6)]
    );
}

#[test]
fn the_exploration_stops_at_its_bound() {
    // Each press adds 1 to g4, so every press reaches a new state.
    let d = disc(
        Vec::new(),
        vec![menu(1, vec![button(1, Vec::new(), set(4, SetOp::Add, 1))])],
        &[4],
    );
    let options = Options {
        max_states: 10,
        ..Options::default()
    };
    let report = check(&d, &options);
    assert_eq!(report.states, 10);
    assert!(
        report
            .findings
            .contains(&Finding::StateBound { states: 10 })
    );
}

#[test]
fn scripts_name_keys_and_may_have_comments() {
    assert_eq!(
        parse_keys("Up Down\n# a comment\n  Left\tRight Enter # Title\nTitle Menu Return\n")
            .unwrap(),
        [
            Key::Up,
            Key::Down,
            Key::Left,
            Key::Right,
            Key::Enter,
            Key::Title,
            Key::Menu,
            Key::Return
        ]
    );
    let err = parse_keys("Up\nUp enter\n").unwrap_err();
    assert_eq!(err.to_string(), "line 2: unknown key `enter`");
    let d = disc(Vec::new(), vec![home()], &[]);
    let vm = Vm::new(&d);
    assert_eq!(vm.run("").unwrap().steps.len(), 1);
    assert_eq!(
        vm.run_file(std::path::Path::new("/nonexistent/script"))
            .unwrap_err()
            .to_string()
            .split(':')
            .next(),
        Some("cannot read the script")
    );
    let _ = Registers::default();
}
