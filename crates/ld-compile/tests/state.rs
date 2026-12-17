//! The program of a disc with state, played command by command against the IR's own
//! semantics: from every state play can reach, every button leads to the menu of the
//! scene, still and buttons the IR gives, with the registers holding the variables'
//! values. Also played as the native writer lowers the commands, and with program
//! chains so small that every list of commands is split over several.

use std::collections::{BTreeSet, VecDeque};

use ld_compile::lower::native_menu;
use ld_compile::nav::{Instruction, Link, NavCommand};
use ld_compile::{
    AdjacencyOverrides, Allocation, Authoring, Command, CompileError, CompiledDisc, Limits, Menu,
    MenuRef, Operand, Pgc, Set, SetOp, allocate, compile,
};
use ld_ir::{
    Action, AtEnd, Button, ButtonHint, ButtonId, Disc, Effect, Life, SceneId, SourceRect,
    VariableId, VideoStandard,
};
use ld_testkit::state::{Model, stateful_disc};

type Gprms = [u16; 16];

/// Plays the compiled program, command by command.
struct Player<'a> {
    program: &'a CompiledDisc,
    /// Plays the instructions the native writer lowers each menu's commands to,
    /// instead of the commands themselves.
    native: bool,
}

impl Player<'_> {
    /// Runs `commands` on `g`: the menu the first jump leads to, if any.
    fn run(&self, commands: &[Command], g: &mut Gprms) -> Option<MenuRef> {
        let mut i = 0;
        while i < commands.len() {
            match commands[i] {
                Command::Set(set) => set.apply(g),
                Command::If { test, then } => {
                    if !test.holds(g) {
                        i += usize::from(then);
                    }
                }
                Command::JumpMenu(to) => return Some(to),
            }
            i += 1;
        }
        None
    }

    /// Runs the native instructions `list` from `line` (counted from 1); every link
    /// is to a menu of titleset 1.
    fn run_native(&self, list: &[NavCommand], line: usize, g: &mut Gprms) -> Next {
        let mut at = line;
        let mut steps = 0;
        while let Some(c) = list.get(at - 1) {
            steps += 1;
            assert!(steps < 10_000, "a loop");
            at += 1;
            if c.condition.is_some_and(|cond| !cond.holds(g)) {
                continue;
            }
            let link = match c.instruction {
                Instruction::Nop | Instruction::SelectButton(_) => None,
                Instruction::Break => return Next::Stop,
                Instruction::Goto(line) => {
                    at = usize::from(line);
                    None
                }
                Instruction::Set(set) => {
                    set.apply(g);
                    None
                }
                Instruction::SetLink { set, link } => {
                    set.apply(g);
                    Some(link)
                }
                Instruction::Link(link) => Some(link),
                other => panic!("{other:?} is not used within a titleset"),
            };
            match link {
                None => {}
                Some(Link::Pgc(n)) => {
                    return Next::Menu(MenuRef {
                        titleset: 1,
                        menu: u32::from(n),
                    });
                }
                Some(Link::TailPgc) => return Next::Tail,
                Some(other) => panic!("{other:?} is not used"),
            }
        }
        Next::Stop
    }

    fn lowered(&self, menu: &Menu) -> ld_compile::lower::NativeMenu {
        native_menu(menu, &mut |to| {
            assert_eq!(to.titleset, 1, "one titleset");
            vec![Link::Pgc(u16::try_from(to.menu).unwrap()).into()]
        })
    }

    /// Enters menu `at`: the still menu its pre commands lead to.
    fn enter(&self, mut at: MenuRef, g: &mut Gprms) -> MenuRef {
        for _ in 0..1000 {
            let menu = self.program.menu(at).unwrap();
            let next = if self.native {
                match self.run_native(&self.lowered(menu).pre, 1, g) {
                    Next::Menu(to) => Some(to),
                    Next::Stop => None,
                    Next::Tail => panic!("a pre command links to the tail"),
                }
            } else {
                self.run(&menu.pre, g)
            };
            match next {
                Some(to) => at = to,
                None => {
                    assert!(menu.still.is_some(), "{at} has no still to show");
                    return at;
                }
            }
        }
        panic!("the pre commands jump round in a circle");
    }

    fn start(&self, g: &mut Gprms) -> MenuRef {
        let to = self.run(&self.program.first_play, g).unwrap();
        self.enter(to, g)
    }

    /// Activates button `number` of menu `at`.
    fn press(&self, at: MenuRef, number: u32, g: &mut Gprms) -> MenuRef {
        let menu = self.program.menu(at).unwrap();
        let to = if self.native {
            let lowered = self.lowered(menu);
            let index = menu
                .buttons
                .iter()
                .position(|b| b.number == number)
                .unwrap();
            match self.run_native(&lowered.buttons[index..=index], 1, g) {
                Next::Menu(to) => to,
                Next::Tail => match self.run_native(&lowered.post, 1, g) {
                    Next::Menu(to) => to,
                    other => panic!("the post commands end in {other:?}"),
                },
                Next::Stop => panic!("the button goes nowhere"),
            }
        } else {
            self.run(&menu.button(number).unwrap().commands(), g)
                .unwrap()
        };
        self.enter(to, g)
    }
}

#[derive(Debug)]
enum Next {
    Menu(MenuRef),
    Tail,
    Stop,
}

/// Checks that menu `at` shows what `model` says, and that the registers hold the
/// variables' values (each local one only in its own scenes).
fn check(
    disc: &Disc,
    program: &CompiledDisc,
    a: &Allocation,
    at: MenuRef,
    g: &Gprms,
    model: &Model,
) {
    let menu = program.menu(at).unwrap();
    assert_eq!(menu.scene, model.scene, "{model:?}");
    assert_eq!(menu.still, Some(model.still(disc)), "{model:?}");
    let shown: Vec<ButtonId> = model.buttons(disc).iter().map(|b| b.id).collect();
    let buttons: Vec<ButtonId> = menu.buttons.iter().map(|b| b.source).collect();
    assert_eq!(buttons, shown, "{model:?}");
    for v in &disc.variables {
        if let Life::Local(list) = &v.life
            && !list.contains(&model.scene)
        {
            continue;
        }
        assert_eq!(
            a.fields[&v.id].value(g),
            model.values[&v.id],
            "{} in {model:?}",
            v.id
        );
    }
}

/// Plays every state play can reach, and returns how many there are.
fn play_everything(disc: &Disc, limits: &Limits, native: bool) -> usize {
    let program = compile(
        disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        limits,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let a = allocate(disc, limits).unwrap();
    for (at, n) in program.command_counts(limits.authoring) {
        assert!(n <= limits.commands_per_pgc, "{at}: {n} commands");
    }
    assert!(program.first_play_commands(limits.authoring) <= limits.commands_per_pgc);
    let player = Player {
        program: &program,
        native,
    };
    let mut g = [0; 16];
    let start = player.start(&mut g);
    let model = Model::start(disc);
    check(disc, &program, &a, start, &g, &model);
    let mut seen = BTreeSet::from([model.clone()]);
    let mut queue = VecDeque::from([(start, g, model)]);
    while let Some((at, g, model)) = queue.pop_front() {
        let menu = program.menu(at).unwrap();
        for b in &menu.buttons {
            let source = disc.scene(model.scene).unwrap().buttons.iter();
            let button = source.clone().find(|x| x.id == b.source).unwrap();
            let mut next_model = model.clone();
            next_model.press(disc, button);
            let mut next_g = g;
            let next = player.press(at, b.number, &mut next_g);
            check(disc, &program, &a, next, &next_g, &next_model);
            if seen.insert(next_model.clone()) {
                queue.push_back((next, next_g, next_model));
            }
        }
    }
    seen.len()
}

#[test]
fn every_reachable_state_plays_as_the_ir_says() {
    let disc = stateful_disc();
    let states = play_everything(&disc, &Limits::NATIVE, false);
    assert!(states > 50, "{states} states");
    for limits in [Limits::NATIVE, Limits::DVDAUTHOR] {
        assert_eq!(play_everything(&disc, &limits, false), states);
    }
    assert_eq!(play_everything(&disc, &Limits::NATIVE, true), states);
}

#[test]
fn small_program_chains_split_every_list() {
    let disc = stateful_disc();
    let states = play_everything(&disc, &Limits::NATIVE, false);
    for commands_per_pgc in [3, 4, 6] {
        let limits = Limits {
            commands_per_pgc,
            ..Limits::NATIVE
        };
        assert_eq!(play_everything(&disc, &limits, false), states);
        assert_eq!(play_everything(&disc, &limits, true), states);
    }
}

#[test]
fn a_scene_compiles_to_a_menu_per_look_and_chains_that_pick_one() {
    let disc = stateful_disc();
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    let looks = |scene: u32| -> Vec<(Option<u8>, Vec<u32>)> {
        program
            .menus()
            .filter(|(_, m)| m.scene == SceneId(scene) && m.still.is_some())
            .map(|(_, m)| {
                (
                    m.still.map(|s| s.hash.0[0]),
                    m.buttons.iter().map(|b| b.source.0).collect(),
                )
            })
            .collect()
    };
    let chains = |scene: u32| {
        program
            .menus()
            .filter(|(_, m)| m.scene == SceneId(scene) && m.still.is_none())
            .count()
    };
    // The hall: lever down without the door, lever up with it. No `on_enter`, so its
    // entry chain is also where the lever leads.
    assert_eq!(
        looks(10),
        [(Some(10), vec![0, 2]), (Some(11), vec![0, 1, 2])]
    );
    assert_eq!(chains(10), 1);
    // The dial room: each still with and without button 2 (but the dial at 5 and up
    // with it shown only when the lever is down); and two chains: one that steps the
    // dial and picks, one that only picks, for button 1.
    assert_eq!(looks(20).len(), 6);
    assert_eq!(chains(20), 2);
    // The stair: below the second step, from it without button 2, and at the top.
    assert_eq!(
        looks(30),
        [
            (Some(30), vec![0, 1]),
            (Some(31), vec![0, 1]),
            (Some(31), vec![0, 1, 2])
        ]
    );
    // First play starts the dial at 2 and enters the hall.
    assert_eq!(program.gprms_used, [0, 1, 2, 3, 4]);
    assert!(
        matches!(program.first_play[0], Command::Set(s) if s.operand == Operand::Constant(2 << 1))
    );
}

#[test]
fn stateless_scenes_of_a_disc_with_state_have_one_menu() {
    let mut disc = stateful_disc();
    for scene in &mut disc.scenes {
        scene.variants.clear();
        scene.on_enter.clear();
        for b in &mut scene.buttons {
            b.when = None;
        }
    }
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap();
    // One menu per scene, each storing the scene's number in g0, then the title and
    // pause menus and the dispatcher's one chain.
    let scenes: Vec<&Menu> = program
        .menus()
        .map(|(_, m)| m)
        .filter(|m| !m.scene.is_screen())
        .collect();
    assert_eq!(scenes.len(), 3);
    for (m, n) in scenes.iter().zip(1..) {
        let store = Set {
            gprm: 0,
            op: SetOp::Mov,
            operand: Operand::Constant(n),
        };
        assert_eq!(m.pre, [Command::Set(store)]);
    }
    let screens: Vec<SceneId> = program
        .menus()
        .map(|(_, m)| m.scene)
        .filter(|s| s.is_screen())
        .collect();
    assert_eq!(
        screens,
        [
            SceneId::TITLE_MENU,
            SceneId::PAUSE_MENU,
            SceneId::DISPATCHER
        ]
    );
}

/// A disc of two scenes whose first runs `toggles` toggles of one variable on entry.
fn toggling(toggles: usize) -> Disc {
    let mut disc = stateful_disc();
    disc.variables.truncate(1);
    disc.scenes.truncate(2);
    let lever = disc.variables[0].id;
    for scene in &mut disc.scenes {
        scene.variants.clear();
        scene.on_enter.clear();
        scene.buttons.truncate(1);
        scene.buttons[0].when = None;
        scene.buttons[0].action = Action {
            effects: Vec::new(),
            go_to: Some(if scene.id == SceneId(10) {
                SceneId(20)
            } else {
                SceneId(10)
            }),
            clips: Vec::new(),
        };
    }
    disc.scenes[0].on_enter = vec![Effect::Toggle { variable: lever }; toggles];
    disc
}

/// The number of commands of each chain of commands only of the first scene.
fn chain_counts(disc: &Disc, limits: &Limits) -> Vec<usize> {
    let program = compile(
        disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        limits,
    )
    .unwrap();
    program
        .command_counts(limits.authoring)
        .filter(|(at, _)| {
            let m = program.menu(*at).unwrap();
            m.scene == SceneId(10) && m.still.is_none()
        })
        .map(|(_, n)| n)
        .collect()
}

#[test]
fn entry_commands_chain_on_past_128() {
    // Each toggle is one instruction; the last of each chain shares one with the jump
    // to the menu or to the next chain.
    // The native writer's chain holds just these; dvdauthor's adds an exit.
    assert_eq!(chain_counts(&toggling(127), &Limits::NATIVE), [127]);
    assert_eq!(chain_counts(&toggling(128), &Limits::NATIVE), [128]);
    assert_eq!(chain_counts(&toggling(129), &Limits::NATIVE), [128, 1]);
    assert_eq!(chain_counts(&toggling(127), &Limits::DVDAUTHOR), [128]);
    assert_eq!(chain_counts(&toggling(128), &Limits::DVDAUTHOR), [128, 2]);
    assert_eq!(chain_counts(&toggling(129), &Limits::DVDAUTHOR), [128, 3]);
    assert_eq!(
        chain_counts(&toggling(400), &Limits::NATIVE),
        [128, 128, 128, 16]
    );
}

#[test]
fn a_disc_whose_state_does_not_fit_is_an_error() {
    let mut disc = stateful_disc();
    disc.variables[1].values = 40_000;
    let err = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap_err();
    assert!(
        matches!(err, CompileError::SteppedTooWide { values: 40_000, .. }),
        "{err}"
    );

    // A scene whose conditions read too many combinations of values.
    let mut disc = stateful_disc();
    for id in 10..14 {
        disc.variables.push(ld_ir::Variable {
            id: VariableId(id),
            values: 300,
            initial: 0,
            life: Life::Game,
        });
        disc.scenes[0].buttons.push(Button {
            id: ButtonId(id),
            rect: SourceRect {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            },
            action: Action::go_to(SceneId(20)),
            hint: ButtonHint::Other,
            when: Some(ld_ir::Condition::AnyBits {
                variable: VariableId(id),
                mask: 0x1FF,
            }),
        });
    }
    let err = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap_err();
    assert!(
        matches!(
            err,
            CompileError::TooManyStates {
                scene: SceneId(10),
                ..
            }
        ),
        "{err}"
    );
    let _ = (Pgc::FirstPlay, Authoring::Native, AtEnd::Wrap);
}

#[test]
fn a_scene_may_have_more_buttons_than_a_menu_if_no_look_shows_more() {
    // Forty buttons on the hall, each shown at one value of a variable: every look
    // shows the hall's own buttons and one of them.
    let with = |shown_at: fn(u16) -> ld_ir::Condition| {
        let mut disc = stateful_disc();
        disc.variables.push(ld_ir::Variable {
            id: VariableId(50),
            values: 40,
            initial: 0,
            life: Life::Game,
        });
        for i in 0..40u16 {
            disc.scenes[0].buttons.push(Button {
                id: ButtonId(100 + u32::from(i)),
                rect: SourceRect {
                    left: 10 * i32::from(i),
                    top: 300,
                    right: 10 * i32::from(i) + 8,
                    bottom: 310,
                },
                action: Action::go_to(SceneId(20)),
                hint: ButtonHint::Other,
                when: Some(shown_at(i)),
            });
        }
        disc
    };
    let disc = with(|i| ld_ir::Condition::equals(VariableId(50), i));
    let hall = disc.scenes[0].id;
    let program = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let most = program
        .menus()
        .filter(|(_, m)| m.scene == hall)
        .map(|(_, m)| m.buttons.len())
        .max()
        .unwrap();
    assert!(most <= 36, "{most}");
    assert!(play_everything(&disc, &Limits::NATIVE, false) > 50);

    // Shown together, they are too many for one look.
    let disc = with(|_| ld_ir::Condition::equals(VariableId(50), 0));
    let err = compile(
        &disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &Limits::NATIVE,
    )
    .unwrap_err();
    assert!(
        matches!(err, CompileError::TooManyButtons { scene, max: 36, .. } if scene == hall),
        "{err}"
    );
}
