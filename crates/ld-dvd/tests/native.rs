//! Compiled programs laid out for the native IFO writer.

mod common;

use std::collections::BTreeMap;

use common::{ring_program, web};
use ld_compile::nav::{CallTarget, Compare, Instruction, Link, MenuKind, Target};
use ld_compile::{
    AdjacencyOverrides, Command, CompiledDisc, Limits, MenuRef, NavCommand, Operand, Set, SetOp,
    compile,
};
use ld_dvd::ifo::{MAX_COMMANDS, Pgc, STILL_FOREVER, VideoTsLayout, read, write};
use ld_dvd::{
    DISPATCH_ENTRY, NativeError, NativeProgram, NativeVob, NativeVobs, menu_number, native_layout,
};
use ld_ir::VideoStandard;

/// A VOB of `sectors` sectors with a VOBU every 4 sectors.
fn vob(sectors: u32, colour: u32) -> NativeVob {
    let mut palette = [0x0010_8080; 16];
    palette[1] = colour;
    NativeVob {
        sectors,
        vobus: (0..sectors).step_by(4).collect(),
        frames: 1,
        palette,
    }
}

/// A VOB for every menu (menu `m` of titleset `t` has `10 + m` sectors) and title.
fn vobs(program: &CompiledDisc) -> NativeVobs {
    NativeVobs {
        menus: program
            .menus()
            .map(|(at, _)| (at, vob(10 + at.menu, at.menu)))
            .collect(),
        titles: (1..=u32::try_from(program.titlesets.len()).unwrap())
            .map(|t| (t, vob(5, 0)))
            .collect(),
        cells: Default::default(),
        shared: Default::default(),
    }
}

fn link(menu: u16) -> NavCommand {
    Instruction::Link(Link::Pgc(menu)).into()
}

fn target(number: u16) -> Set {
    Set {
        gprm: 1,
        op: SetOp::Mov,
        operand: Operand::Constant(number),
    }
}

/// The commands that jump from the video manager to menu `number` of `titleset`.
fn from_manager(number: u16, titleset: u8) -> Vec<NavCommand> {
    vec![
        Instruction::Set(target(number)).into(),
        Instruction::Jump(Target::TitlesetMenu {
            titleset,
            title: 1,
            menu: DISPATCH_ENTRY,
        })
        .into(),
    ]
}

/// Where the player is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Domain {
    Manager,
    Titleset(usize),
}

/// Runs the native program as the DVD VM would, from `commands` run in `domain`,
/// through every chain they lead to, until a chain shows its cell: the menu it is.
fn land(layout: &VideoTsLayout, domain: Domain, commands: &[NavCommand]) -> MenuRef {
    let mut gprms = [0u16; 16];
    let mut domain = domain;
    let mut commands = commands.to_vec();
    let chains = |domain: Domain| match domain {
        Domain::Manager => &layout.manager_menus,
        Domain::Titleset(t) => &layout.titlesets[t - 1].menus.pgcs,
    };
    let entry = |domain: Domain, kind: MenuKind| {
        let n = chains(domain)
            .iter()
            .position(|p| p.entry == Some(kind))
            .unwrap_or_else(|| panic!("{domain:?} has no {kind:?} menu"));
        n + 1
    };
    for _ in 0..20 {
        let mut line = 0;
        let mut next = None;
        while line < commands.len() {
            let command = commands[line];
            line += 1;
            if command.condition.is_some_and(|c| !c.holds(&gprms)) {
                continue;
            }
            let set = |gprms: &mut [u16; 16], set: Set| {
                assert_eq!(set.op, SetOp::Mov);
                let Operand::Constant(c) = set.operand else {
                    panic!("only constants are set")
                };
                gprms[usize::from(set.gprm)] = c;
            };
            let link = |link: Link| match link {
                Link::Pgc(n) => usize::from(n),
                other => panic!("unexpected link {other:?}"),
            };
            match command.instruction {
                Instruction::SelectButton(_) => {}
                Instruction::Goto(l) => line = usize::from(l) - 1,
                Instruction::Set(s) => set(&mut gprms, s),
                Instruction::Link(l) => next = Some((domain, link(l))),
                Instruction::SetLink { set: s, link: l } => {
                    set(&mut gprms, s);
                    next = Some((domain, link(l)));
                }
                Instruction::Jump(Target::ManagerPgc(n)) => {
                    next = Some((Domain::Manager, usize::from(n)));
                }
                Instruction::Jump(Target::ManagerMenu(kind)) => {
                    next = Some((Domain::Manager, entry(Domain::Manager, kind)));
                }
                Instruction::Jump(Target::TitlesetMenu { titleset, menu, .. }) => {
                    let to = Domain::Titleset(usize::from(titleset));
                    next = Some((to, entry(to, menu)));
                }
                other => panic!("unexpected {other:?}"),
            }
            if next.is_some() {
                break;
            }
        }
        let Some((to, n)) = next else {
            panic!("the commands of {domain:?} fall through: {commands:?}")
        };
        domain = to;
        let pgc = &chains(domain)[n - 1];
        assert!(pgc.pre.len() + pgc.post.len() <= MAX_COMMANDS);
        if !pgc.cells.is_empty() {
            let Domain::Titleset(t) = domain else {
                panic!("the video manager has no menu with a still")
            };
            return MenuRef {
                titleset: u32::try_from(t).unwrap(),
                menu: u32::try_from(n).unwrap(),
            };
        }
        commands = pgc.pre.clone();
    }
    panic!("the commands go round in a circle")
}

/// Checks that every button, first play and the remote's keys land on the menu their
/// command jumps to.
fn every_jump_lands(program: &CompiledDisc, native: &NativeProgram) {
    let layout = &native.layout;
    let to = |c: Command| {
        let Command::JumpMenu(at) = c else {
            panic!("not a jump");
        };
        at
    };
    assert_eq!(
        land(layout, Domain::Manager, &layout.first_play),
        to(program.first_play[0])
    );
    let title = layout
        .manager_menus
        .iter()
        .find(|p| p.entry == Some(MenuKind::Title))
        .unwrap();
    assert_eq!(
        land(layout, Domain::Manager, &title.pre),
        to(program.remote.title.unwrap())
    );
    for (t, titleset) in layout.titlesets.iter().enumerate() {
        let root = titleset
            .menus
            .pgcs
            .iter()
            .find(|p| p.entry == Some(MenuKind::Root))
            .unwrap();
        assert_eq!(
            land(layout, Domain::Titleset(t + 1), &root.pre),
            to(program.remote.menu.unwrap())
        );
    }
    for (at, menu) in program.menus() {
        let domain = Domain::Titleset(at.titleset as usize);
        for (b, command) in menu.buttons.iter().zip(&native.buttons[&at]) {
            assert_eq!(
                land(layout, domain, &[*command]),
                to(b.command),
                "button {} of {at}",
                b.number
            );
        }
    }
}

#[test]
fn a_ring_of_150_menus_in_one_titleset_lays_out_and_reads_back() {
    for standard in VideoStandard::ALL {
        let program = ring_program(150, 200, standard);
        assert_eq!(program.titlesets.len(), 1);
        let native = native_layout(&program, &vobs(&program)).unwrap();
        let layout = &native.layout;

        // First play and the Title key set the entry's number and jump to the
        // titleset's dispatcher, which has nothing to choose from.
        assert_eq!(layout.first_play, from_manager(1, 1));
        assert_eq!(
            layout.manager_menus,
            [Pgc::commands(Some(MenuKind::Title), from_manager(1, 1))]
        );
        let menus = &layout.titlesets[0].menus;
        assert_eq!(
            menus.pgcs.len(),
            152,
            "{standard}: 150 menus, the root and the dispatcher"
        );
        assert_eq!(
            menus.pgcs[150],
            Pgc::commands(Some(MenuKind::Root), vec![link(1)])
        );
        assert_eq!(
            menus.pgcs[151],
            Pgc::commands(Some(DISPATCH_ENTRY), vec![link(1)])
        );
        // Menu 100: the default button, one cell, all of its VOB, after the VOBs of
        // menus 1 to 99.
        let pgc = &menus.pgcs[99];
        let start: u32 = (1..100).map(|m| 10 + m).sum();
        let menu = program
            .menu(MenuRef {
                titleset: 1,
                menu: 100,
            })
            .unwrap();
        let default = u16::try_from(menu.default_button).unwrap();
        assert_eq!(
            pgc.pre,
            [Instruction::SelectButton(Operand::Constant(default)).into()]
        );
        assert!(pgc.post.is_empty());
        assert_eq!(pgc.cells.len(), 1);
        let cell = pgc.cells[0];
        assert_eq!((cell.vob_id, cell.cell_id), (100, 1));
        assert_eq!(cell.first_sector, start);
        assert_eq!(cell.last_vobu_start, start + 108);
        assert_eq!(cell.last_sector, start + 109);
        assert_eq!(cell.still_time, STILL_FOREVER);
        assert_eq!(pgc.palette[1], 100);
        assert_eq!(menus.vob_sectors, (1..=150).map(|m| 10 + m).sum::<u32>());
        assert!(menus.vobus.contains(&(start + 108)));

        // Buttons go back and forward round the ring.
        assert_eq!(
            native.buttons[&MenuRef {
                titleset: 1,
                menu: 1
            }],
            [link(150), link(2)]
        );
        assert_eq!(
            native.buttons[&MenuRef {
                titleset: 1,
                menu: 150
            }],
            [link(149), link(1)]
        );

        // The title plays its VOB and calls the root menu.
        let title = &layout.titlesets[0].titles.pgcs[0];
        assert_eq!(
            title.post,
            [Instruction::Call {
                target: CallTarget::TitlesetMenu(MenuKind::Root),
                resume_cell: 1
            }
            .into()]
        );
        assert_eq!(title.cells[0].last_sector, 4);
        assert_eq!(title.cells[0].still_time, 0);

        every_jump_lands(&program, &native);
        let files = write(layout).unwrap();
        assert_eq!(
            read(&files.video_manager, &files.titlesets).unwrap(),
            *layout
        );
    }
}

#[test]
fn chains_that_share_a_clip_s_vob_play_the_same_cell() {
    let mut program = ring_program(6, 200, VideoStandard::Pal);
    let clip = ld_ir::Clip {
        media: ld_ir::MediaRef {
            hash: ld_ir::ContentHash([1; 32]),
            kind: ld_ir::MediaKind::Clip,
        },
        millis: 2000,
    };
    // Menus 2 and 3 play the same clip, then go on to menus 1 and 4.
    for (menu, to) in [(1, 1), (2, 4)] {
        let m = &mut program.titlesets[0].menus[menu];
        m.still = None;
        m.buttons.clear();
        m.default_button = 0;
        m.clips = vec![clip];
        m.post = vec![Command::JumpMenu(MenuRef {
            titleset: 1,
            menu: to,
        })];
    }
    let at = |menu| MenuRef { titleset: 1, menu };
    let mut vobs = vobs(&program);
    let first = vobs.menus[&at(2)].clone();
    vobs.menus.insert(at(3), first);
    vobs.shared.insert((at(3), 0), (at(2), 0));
    let native = native_layout(&program, &vobs).unwrap();
    let menus = &native.layout.titlesets[0].menus;
    let (two, three, four) = (
        menus.pgcs[1].cells[0],
        menus.pgcs[2].cells[0],
        menus.pgcs[3].cells[0],
    );
    assert_eq!(three, two);
    assert_eq!((two.vob_id, two.first_sector, two.still_time), (2, 11, 0));
    // The menus after it follow on as if it were not there twice.
    assert_eq!((four.vob_id, four.first_sector), (3, 11 + 12));
    let sectors: u32 = [1, 2, 4, 5, 6].iter().map(|m| 10 + m).sum();
    assert_eq!(menus.vob_sectors, sectors);
    let files = write(&native.layout).unwrap();
    assert_eq!(
        read(&files.video_manager, &files.titlesets).unwrap(),
        native.layout
    );
}

#[test]
fn jumps_between_titlesets_go_through_the_dispatchers() {
    // Two titlesets, of scenes 1 to 3 and 4 and 5: scene 1 goes back to scene 5 and
    // scene 3 forward to scene 4, in the other titleset; scene 4 goes back to scene 3
    // and scene 5 forward to scene 1, the entry, where first play and the keys go too.
    let program = ring_program(5, 3, VideoStandard::Pal);
    assert_eq!(program.titlesets.len(), 2);
    let native = native_layout(&program, &vobs(&program)).unwrap();
    let layout = &native.layout;
    let at = |titleset, menu| MenuRef { titleset, menu };
    assert_eq!(menu_number(&program, at(2, 2)), Some(5));
    assert_eq!(menu_number(&program, at(2, 3)), None);

    // A button to the other titleset sets g1 and links to the titleset's way out,
    // after its 3 menus and the root.
    let way_out = |number, pgc| -> NavCommand {
        Instruction::SetLink {
            set: target(number),
            link: Link::Pgc(pgc),
        }
        .into()
    };
    assert_eq!(native.buttons[&at(1, 1)], [way_out(5, 5), link(2)]);
    assert_eq!(native.buttons[&at(1, 3)], [link(2), way_out(4, 5)]);
    assert_eq!(native.buttons[&at(2, 2)], [link(1), way_out(1, 4)]);
    let manager_dispatcher: NavCommand = Instruction::Jump(Target::ManagerPgc(2)).into();
    let ts1 = &layout.titlesets[0].menus.pgcs;
    assert_eq!(ts1.len(), 6);
    assert_eq!(ts1[4], Pgc::commands(None, vec![manager_dispatcher]));
    // Titleset 1's dispatcher: the entry and menu 3 are reached from elsewhere.
    assert_eq!(
        ts1[5],
        Pgc::commands(
            Some(DISPATCH_ENTRY),
            vec![
                NavCommand::when(
                    1,
                    Compare::Eq,
                    Operand::Constant(1),
                    Instruction::Link(Link::Pgc(1))
                ),
                link(3),
            ]
        )
    );
    let ts2 = &layout.titlesets[1].menus.pgcs;
    assert_eq!(ts2.len(), 5);
    // The Menu key in titleset 2 goes to the entry through the way out.
    assert_eq!(
        ts2[2],
        Pgc::commands(Some(MenuKind::Root), vec![way_out(1, 4)])
    );
    assert_eq!(ts2[3], Pgc::commands(None, vec![manager_dispatcher]));
    // Titleset 2's dispatcher: menu 4 is its first, 5 its second.
    assert_eq!(
        ts2[4],
        Pgc::commands(
            Some(DISPATCH_ENTRY),
            vec![
                NavCommand::when(
                    1,
                    Compare::Eq,
                    Operand::Constant(4),
                    Instruction::Link(Link::Pgc(1))
                ),
                link(2),
            ]
        )
    );
    // The video manager's dispatcher, after the title menu: menus up to 3 are in
    // titleset 1, the rest in titleset 2.
    let jump = |titleset| -> NavCommand {
        Instruction::Jump(Target::TitlesetMenu {
            titleset,
            title: 1,
            menu: DISPATCH_ENTRY,
        })
        .into()
    };
    assert_eq!(
        layout.manager_menus[1],
        Pgc::commands(
            None,
            vec![
                NavCommand::when(1, Compare::Gt, Operand::Constant(3), Instruction::Goto(3)),
                jump(1),
                jump(2),
            ]
        )
    );

    every_jump_lands(&program, &native);
    let files = write(layout).unwrap();
    assert_eq!(
        read(&files.video_manager, &files.titlesets).unwrap(),
        *layout
    );
}

#[test]
fn more_menus_than_dvdauthor_can_address_lay_out_under_the_native_limits() {
    // 4,000 menus in 16 titlesets of at most 256, each with a button far away: every
    // titleset jumps to most others, and its dispatcher takes two or more chains.
    let program = compile(
        &web(4000),
        &AdjacencyOverrides::default(),
        VideoStandard::Ntsc,
        &Limits {
            menus_per_titleset: 256,
            ..Limits::NATIVE
        },
    )
    .unwrap();
    assert_eq!(program.titlesets.len(), 16);
    let native = native_layout(&program, &vobs(&program)).unwrap();
    let layout = &native.layout;
    let longest = layout
        .titlesets
        .iter()
        .map(|t| t.menus.pgcs.len())
        .max()
        .unwrap();
    assert!(longest > 252, "dispatchers of more than one chain");
    every_jump_lands(&program, &native);
    let files = write(layout).unwrap();
    assert_eq!(
        read(&files.video_manager, &files.titlesets).unwrap(),
        *layout
    );
}

#[test]
fn the_video_managers_dispatcher_spreads_over_chains() {
    // 99 titlesets of one menu, each scene jumping to every other one through the far
    // button: 99 cases of two commands do not fit in one chain.
    let limits = Limits {
        menus_per_titleset: 1,
        ..Limits::NATIVE
    };
    let program = compile(
        &web(99),
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        &limits,
    )
    .unwrap();
    let native = native_layout(&program, &vobs(&program)).unwrap();
    let manager = &native.layout.manager_menus;
    assert_eq!(manager.len(), 3, "the title menu and two chains");
    assert_eq!(manager[1].pre.len(), 127);
    assert_eq!(manager[1].pre[126], link(3));
    every_jump_lands(&program, &native);
}

#[test]
fn what_the_layout_cannot_express_is_refused() {
    let program = ring_program(3, 3, VideoStandard::Ntsc);
    let vobs = vobs(&program);
    native_layout(&program, &vobs).unwrap();

    let mut p = program.clone();
    p.remote.r#return = p.remote.menu;
    assert_eq!(native_layout(&p, &vobs), Err(NativeError::ReturnKey));

    let mut p = program.clone();
    p.titlesets.clear();
    assert_eq!(native_layout(&p, &vobs), Err(NativeError::NoTitleset));

    let nowhere = MenuRef {
        titleset: 2,
        menu: 1,
    };
    let mut p = program.clone();
    p.titlesets[0].menus[0].buttons[0].command = Command::JumpMenu(nowhere);
    assert_eq!(
        native_layout(&p, &vobs),
        Err(NativeError::NoSuchMenu(nowhere))
    );

    let at = MenuRef {
        titleset: 1,
        menu: 2,
    };
    let mut v = vobs.clone();
    v.menus.remove(&at);
    assert_eq!(
        native_layout(&program, &v),
        Err(NativeError::MissingMenuVob(at))
    );

    let mut v = vobs.clone();
    v.titles = BTreeMap::new();
    assert_eq!(
        native_layout(&program, &v),
        Err(NativeError::MissingTitleVob(1))
    );

    for vobus in [vec![], vec![1, 2], vec![0, 4, 4], vec![0, 12]] {
        let mut v = vobs.clone();
        v.menus.get_mut(&at).unwrap().vobus = vobus.clone();
        assert!(
            matches!(native_layout(&program, &v), Err(NativeError::BadVob(_))),
            "{vobus:?}"
        );
    }
}
