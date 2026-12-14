//! Programs with state through both authoring backends: dvdauthor accepts every kind
//! of command and writes the instructions the compiler lowers them to; the synthetic
//! disc with state authors with dvdauthor and natively, each program chain holding
//! the number of commands the compiler counted, and makes a disc image with
//! genisoimage. Skipped, with a message, where the tools are not installed.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{encode_stills, picture, scratch, three_scene_program, three_scenes, tool};
use ld_cache::Cache;
use ld_compile::lower::lower;
use ld_compile::nav::{Instruction, Link, NavCommand};
use ld_compile::remote::{pause_screen, title_screen};
use ld_compile::{
    AdjacencyOverrides, Authoring, Command, CompiledDisc, Limits, MenuRef, Operand, Set, SetOp,
    Test, compile,
};
use ld_dvd::ifo::{VideoTsLayout, read};
use ld_dvd::{Backend, DiscMedia, DvdauthorBackend, DvdauthorTools, NativeBackend, menu_number};
use ld_ir::{Comparison, Disc, MediaRef, VideoStandard};
use ld_testkit::state::stateful_disc;
use ld_udf::{GenisoimageWriter, ImageWriter};

/// The epoch the tests author with.
const EPOCH: u64 = 1_000_000_000;

fn dvdauthor_tools() -> Option<DvdauthorTools> {
    let (Some(ffmpeg), Some(spumux), Some(dvdauthor)) =
        (tool("ffmpeg"), tool("spumux"), tool("dvdauthor"))
    else {
        return None;
    };
    Some(DvdauthorTools {
        ffmpeg,
        spumux,
        dvdauthor,
    })
}

/// The IFOs of the `VIDEO_TS` at `dir`, read back.
fn layout(dir: &Path, titlesets: usize) -> VideoTsLayout {
    let vmg = fs::read(dir.join("VIDEO_TS.IFO")).unwrap();
    let vts: Vec<Vec<u8>> = (1..=titlesets)
        .map(|t| fs::read(dir.join(format!("VTS_{t:02}_0.IFO"))).unwrap())
        .collect();
    read(&vmg, &vts).unwrap()
}

/// A jump within the titleset, as both backends write it.
fn link(to: MenuRef) -> Vec<NavCommand> {
    vec![Link::Pgc(u16::try_from(to.menu).unwrap()).into()]
}

fn set(gprm: u8, op: SetOp, operand: Operand) -> Command {
    Command::Set(Set { gprm, op, operand })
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

#[test]
fn dvdauthor_accepts_every_kind_of_command_and_writes_what_the_compiler_lowers() {
    let Some(tools) = dvdauthor_tools() else {
        return;
    };
    let standard = VideoStandard::Pal;
    let mut program = three_scene_program(standard);
    let home = MenuRef {
        titleset: 1,
        menu: 1,
    };
    // Every operation with a constant and with a register, every comparison, blocks
    // folded into one instruction and not, nested, a set merged with a link, and a
    // block at the end.
    let mut pre = Vec::new();
    let ops = [
        SetOp::Mov,
        SetOp::Add,
        SetOp::Sub,
        SetOp::Mul,
        SetOp::Div,
        SetOp::Mod,
        SetOp::And,
        SetOp::Or,
        SetOp::Xor,
    ];
    for (op, n) in ops.into_iter().zip(1..) {
        pre.push(set(3, op, Operand::Constant(n * 1000 + 7)));
        pre.push(set(4, op, Operand::Gprm(1)));
    }
    let compares = [
        Comparison::Eq,
        Comparison::Ne,
        Comparison::Lt,
        Comparison::Le,
        Comparison::Gt,
        Comparison::Ge,
    ];
    for (compare, n) in compares.into_iter().zip(1..) {
        pre.push(when(5, compare, n, 1));
        pre.push(set(6, SetOp::Mov, Operand::Constant(n)));
        pre.push(when(1, compare, 300 + n, 1));
        pre.push(Command::JumpMenu(home));
    }
    // A jump to another titleset under a test: a set-and-link to the way out, which
    // has no room for the test.
    let away = MenuRef {
        titleset: 2,
        menu: 1,
    };
    pre.extend([when(5, Comparison::Eq, 9, 1), Command::JumpMenu(away)]);
    pre.extend([
        when(7, Comparison::Lt, 3, 4),
        when(8, Comparison::Ge, 40_000, 1),
        Command::JumpMenu(home),
        set(9, SetOp::Mov, Operand::Constant(1)),
        Command::JumpMenu(home),
        set(10, SetOp::Xor, Operand::Constant(0x8000)),
        when(11, Comparison::Ne, 0, 2),
        set(12, SetOp::Mov, Operand::Gprm(3)),
        set(12, SetOp::Add, Operand::Constant(1)),
    ]);
    let at = MenuRef {
        titleset: 1,
        menu: 2,
    };
    program.titlesets[0].menus[1].pre = pre.clone();
    // A button that sets a register and jumps, in one instruction, and one that
    // needs the menu's program chain.
    let menu = &mut program.titlesets[0].menus[0];
    menu.buttons[0].before = vec![set(5, SetOp::Xor, Operand::Constant(1))];
    menu.buttons[1].before = vec![
        when(3, Comparison::Gt, 4, 1),
        set(3, SetOp::Sub, Operand::Constant(5)),
    ];

    let scratch = scratch("state-every-command");
    let cache = Cache::new(scratch.path());
    let stills = encode_stills(&cache, &tools.ffmpeg, standard);
    let media = DiscMedia::new(&three_scenes(), stills);
    let backend = DvdauthorBackend::new(cache, tools, EPOCH);
    let video_ts = backend.author(&program, &media).unwrap();

    let ifos = layout(&video_ts.dir, program.titlesets.len());
    let pgc = &ifos.titlesets[0].menus.pgcs[1];
    let mut expected: Vec<NavCommand> = vec![
        ld_compile::nav::Instruction::SelectButton(Operand::Constant(
            u16::try_from(program.menu(at).unwrap().default_button).unwrap(),
        ))
        .into(),
    ];
    // The way out of titleset 1 follows its two menus.
    let number = menu_number(&program, away).unwrap();
    expected.extend(lower(&pre, 2, &mut |to| {
        if to.titleset == 1 {
            return link(to);
        }
        assert_eq!(to, away);
        vec![
            Instruction::SetLink {
                set: Set {
                    gprm: 1,
                    op: SetOp::Mov,
                    operand: Operand::Constant(number),
                },
                link: Link::Pgc(3),
            }
            .into(),
        ]
    }));
    assert_eq!(pgc.pre, expected);
    let counts: BTreeMap<MenuRef, usize> = program.command_counts(Authoring::Dvdauthor).collect();
    for (t, titleset) in ifos.titlesets.iter().enumerate() {
        for (m, pgc) in titleset.menus.pgcs.iter().enumerate() {
            let at = MenuRef {
                titleset: u32::try_from(t + 1).unwrap(),
                menu: u32::try_from(m + 1).unwrap(),
            };
            if let Some(&count) = counts.get(&at) {
                assert_eq!(pgc.command_count(), count, "{at}");
            }
        }
    }
}

/// The still of each media reference of the synthetic disc with state, encoded.
fn stateful_stills(
    cache: &Cache,
    ffmpeg: &ld_cache::ExternalTool,
    disc: &Disc,
    standard: VideoStandard,
) -> BTreeMap<MediaRef, std::path::PathBuf> {
    let mut refs: Vec<MediaRef> = Vec::new();
    for scene in &disc.scenes {
        refs.push(scene.still);
        refs.extend(scene.variants.iter().map(|v| v.still));
    }
    let mut stills: BTreeMap<MediaRef, std::path::PathBuf> = refs
        .into_iter()
        .map(|r| {
            let picture = picture(u32::from(r.hash.0[0]));
            let encoded = ld_media::encode_still(cache, ffmpeg, &picture, standard).unwrap();
            (r, encoded.path)
        })
        .collect();
    // The title and pause menus.
    for screen in [title_screen(), pause_screen()] {
        let encoded = ld_media::encode_still(cache, ffmpeg, &screen.render(), standard).unwrap();
        stills.insert(screen.still(), encoded.path);
    }
    stills
}

/// Checks that every program chain of `program`'s menus authored at `dir` holds the
/// commands the compiler counted for `authoring`, and the first play too.
fn check_counts(program: &CompiledDisc, dir: &Path, authoring: Authoring) {
    let ifos = layout(dir, program.titlesets.len());
    for (at, count) in program.command_counts(authoring) {
        let pgc = &ifos.titlesets[at.titleset as usize - 1].menus.pgcs[at.menu as usize - 1];
        assert_eq!(pgc.command_count(), count, "{authoring:?}: {at}");
    }
    assert_eq!(
        ifos.first_play.len(),
        program.first_play_commands(authoring),
        "{authoring:?}: first play"
    );
}

#[test]
fn a_disc_with_state_authors_with_both_backends_and_makes_an_image() {
    let (Some(tools), Some(genisoimage)) = (dvdauthor_tools(), tool("genisoimage")) else {
        return;
    };
    let disc = stateful_disc();
    for standard in VideoStandard::ALL {
        let scratch = scratch(&format!("state-{standard}"));
        let cache = Cache::new(scratch.path());
        let stills = stateful_stills(&cache, &tools.ffmpeg, &disc, standard);
        let media = DiscMedia::new(&disc, stills);
        let writer = GenisoimageWriter::new(cache.clone(), genisoimage.clone(), EPOCH).unwrap();
        // Several titlesets, so that buttons jump between them too.
        for (authoring, base) in [
            (Authoring::Dvdauthor, Limits::DVDAUTHOR),
            (Authoring::Native, Limits::NATIVE),
        ] {
            let limits = Limits {
                menus_per_titleset: 10,
                ..base
            };
            let program =
                compile(&disc, &AdjacencyOverrides::default(), standard, &limits).unwrap();
            assert!(program.titlesets.len() > 1, "{standard} {authoring:?}");
            let video_ts = match authoring {
                Authoring::Dvdauthor => DvdauthorBackend::new(cache.clone(), tools.clone(), EPOCH)
                    .author(&program, &media)
                    .unwrap(),
                Authoring::Native => NativeBackend::new(cache.clone(), tools.ffmpeg.clone())
                    .author(&program, &media)
                    .unwrap(),
            };
            check_counts(&program, &video_ts.dir, authoring);
            let image = writer.write_image(&video_ts.dir).unwrap();
            assert!(
                fs::metadata(&image.path).unwrap().len() > 0,
                "{standard} {authoring:?}"
            );
        }
    }
}
