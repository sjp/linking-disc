//! Compiled programs laid out for the native IFO writer.

mod common;

use std::collections::BTreeMap;

use common::ring_program;
use ld_compile::nav::{CallTarget, Instruction, Link, MenuKind, Target};
use ld_compile::{CompiledDisc, MenuRef, NavCommand, Operand};
use ld_dvd::ifo::{Pgc, STILL_FOREVER, read, write};
use ld_dvd::{CommandAt, NativeError, NativeVob, NativeVobs, native_layout};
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
    }
}

fn link(menu: u16) -> NavCommand {
    Instruction::Link(Link::Pgc(menu)).into()
}

fn root(titleset: u8) -> NavCommand {
    Instruction::Jump(Target::TitlesetMenu {
        titleset,
        title: 1,
        menu: MenuKind::Root,
    })
    .into()
}

#[test]
fn a_ring_of_150_menus_in_one_titleset_lays_out_and_reads_back() {
    for standard in VideoStandard::ALL {
        let program = ring_program(150, 200, standard);
        assert_eq!(program.titlesets.len(), 1);
        let native = native_layout(&program, &vobs(&program)).unwrap();
        let layout = &native.layout;

        assert_eq!(layout.first_play, [root(1)]);
        assert_eq!(
            layout.manager_menus,
            [Pgc::commands(Some(MenuKind::Title), vec![root(1)])]
        );
        let menus = &layout.titlesets[0].menus;
        assert_eq!(menus.pgcs.len(), 151, "{standard}: 150 menus and the root");
        assert_eq!(
            menus.pgcs[150],
            Pgc::commands(Some(MenuKind::Root), vec![link(1)])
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

        let files = write(layout).unwrap();
        assert_eq!(
            read(&files.video_manager, &files.titlesets).unwrap(),
            *layout
        );
    }
}

#[test]
fn jumps_between_titlesets_go_through_the_title_menu_when_it_leads_there() {
    // Two titlesets, of scenes 1 to 3 and 4 and 5. Scene 1 goes back to scene 5, in
    // the other titleset, which only the dispatcher the layout lacks could reach.
    let program = ring_program(5, 3, VideoStandard::Pal);
    assert_eq!(program.titlesets.len(), 2);
    let entry = MenuRef {
        titleset: 1,
        menu: 1,
    };
    assert_eq!(
        native_layout(&program, &vobs(&program)),
        Err(NativeError::CrossTitleset {
            from: CommandAt::Menu(entry),
            to: MenuRef {
                titleset: 2,
                menu: 2
            }
        })
    );

    // Once every jump between titlesets goes to the entry scene, the Title key's
    // menu, they go through the title menu.
    let mut program = program;
    for (ts, t) in program.titlesets.iter_mut().zip(1u32..) {
        for menu in &mut ts.menus {
            for button in &mut menu.buttons {
                let ld_compile::Command::JumpMenu(to) = button.command;
                if to.titleset != t {
                    button.command = ld_compile::Command::JumpMenu(entry);
                }
            }
        }
    }
    let native = native_layout(&program, &vobs(&program)).unwrap();
    let title_menu: NavCommand = Instruction::Jump(Target::ManagerMenu(MenuKind::Title)).into();
    assert_eq!(
        native.buttons[&MenuRef {
            titleset: 2,
            menu: 2
        }],
        [link(1), title_menu]
    );
    // The Menu key in titleset 2 also goes to the entry through the title menu, which
    // goes there through the root menu of titleset 1.
    assert_eq!(
        native.layout.titlesets[1].menus.pgcs[2],
        Pgc::commands(Some(MenuKind::Root), vec![title_menu])
    );
    assert_eq!(native.layout.manager_menus[0].pre, [root(1)]);
    assert_eq!(
        native.layout.titlesets[0].menus.pgcs[3],
        Pgc::commands(Some(MenuKind::Root), vec![link(1)])
    );
    let files = write(&native.layout).unwrap();
    assert_eq!(
        read(&files.video_manager, &files.titlesets).unwrap(),
        native.layout
    );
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
