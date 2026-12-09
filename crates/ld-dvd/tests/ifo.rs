//! The native IFO writer on synthetic layouts: what it writes byte by byte, that its
//! reader gives the layout back, and what it refuses.

use ld_compile::nav::{CallTarget, Instruction, Link, MenuKind, Target};
use ld_compile::{NavCommand, Operand};
use ld_dvd::ifo::{
    BLACK, Cell, Domain, DomainAt, LayoutError, PROVIDER, Pgc, PgcAt, STILL_FOREVER, Streams,
    TitlesetLayout, VideoTsLayout, read, write,
};
use ld_ir::VideoStandard;

const SECTOR: usize = 2048;

fn be16(bytes: &[u8], at: usize) -> usize {
    usize::from(u16::from_be_bytes([bytes[at], bytes[at + 1]]))
}

fn be32(bytes: &[u8], at: usize) -> usize {
    usize::try_from(u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())).unwrap()
}

fn root(titleset: u8) -> NavCommand {
    Instruction::Jump(Target::TitlesetMenu {
        titleset,
        title: 1,
        menu: MenuKind::Root,
    })
    .into()
}

/// A still menu: its default button, one cell of `sectors` sectors in VOB `vob` from
/// `first`, one VOBU, and a button palette.
fn menu(vob: u16, first: u32, sectors: u32, button: u16) -> Pgc {
    let mut palette = [BLACK; 16];
    palette[1] = 0x00eb_8080;
    palette[2] = 0x00b8_a51f;
    Pgc {
        entry: None,
        pre: vec![Instruction::SelectButton(Operand::Constant(button)).into()],
        post: Vec::new(),
        cell_commands: Vec::new(),
        cells: vec![Cell {
            vob_id: vob,
            cell_id: 1,
            first_sector: first,
            last_vobu_start: first,
            last_sector: first + sectors - 1,
            frames: 1,
            still_time: STILL_FOREVER,
            command: 0,
        }],
        palette,
        go_up: 0,
    }
}

/// One titleset of `menus` still menus of `sectors` sectors each, menu `m` linking to
/// menu `m + 1`, then the root menu, which links to menu 1; and a title of one cell.
fn titleset(menus: u16, sectors: u32) -> TitlesetLayout {
    let mut pgcs: Vec<Pgc> = (1..=menus)
        .map(|m| {
            let mut pgc = menu(m, u32::from(m - 1) * sectors, sectors, 1);
            pgc.post = vec![Link::Pgc(m % menus + 1).into()];
            pgc
        })
        .collect();
    pgcs.push(Pgc::commands(
        Some(MenuKind::Root),
        vec![Link::Pgc(1).into()],
    ));
    let mut title = menu(1, 0, 3, 1);
    title.pre.clear();
    title.cells[0].still_time = 0;
    title.palette = [BLACK; 16];
    title.post = vec![
        Instruction::Call {
            target: CallTarget::TitlesetMenu(MenuKind::Root),
            resume_cell: 1,
        }
        .into(),
    ];
    TitlesetLayout {
        menus: Domain {
            pgcs,
            vob_sectors: u32::from(menus) * sectors,
            vobus: (0..u32::from(menus)).map(|m| m * sectors).collect(),
            streams: Streams {
                audio: true,
                subpicture: true,
            },
        },
        titles: Domain {
            pgcs: vec![title],
            vob_sectors: 3,
            vobus: vec![0],
            streams: Streams {
                audio: true,
                subpicture: false,
            },
        },
    }
}

/// A disc whose first titleset has `menus` menus and whose second has 2.
fn disc(standard: VideoStandard, menus: u16) -> VideoTsLayout {
    VideoTsLayout {
        standard,
        provider: PROVIDER.to_owned(),
        first_play: vec![root(1)],
        manager_menus: vec![Pgc::commands(Some(MenuKind::Title), vec![root(2)])],
        titlesets: vec![titleset(menus, 40), titleset(2, 7)],
    }
}

#[test]
fn a_titleset_of_more_than_99_menus_reads_back_as_written() {
    for standard in VideoStandard::ALL {
        let layout = disc(standard, 150);
        let files = write(&layout).unwrap();
        assert_eq!(write(&layout).unwrap(), files, "{standard}: the same bytes");
        let back = read(&files.video_manager, &files.titlesets).unwrap();
        assert_eq!(back, layout, "{standard}");
        for ifo in std::iter::once(&files.video_manager).chain(&files.titlesets) {
            assert_eq!(ifo.len() % SECTOR, 0, "{standard}: whole sectors");
        }
    }
}

#[test]
fn the_titleset_tables_are_where_the_management_table_says() {
    let layout = disc(VideoStandard::Pal, 150);
    let files = write(&layout).unwrap();
    let vts = &files.titlesets[0];
    let ifo_sectors = vts.len() / SECTOR;
    assert_eq!(&vts[..12], b"DVDVIDEO-VTS");
    assert_eq!(vts[0x21], 0x11, "version 1.1");
    assert_eq!(be32(vts, 0x1c), ifo_sectors - 1);
    // IFO, 150 menus of 40 sectors, a title of 3, the BUP.
    assert_eq!(be32(vts, 0x0c), 2 * ifo_sectors + 6000 + 3 - 1);
    assert_eq!(be32(vts, 0xc0), ifo_sectors, "the menu VOB follows the IFO");
    assert_eq!(be32(vts, 0xc4), ifo_sectors + 6000, "then the title VOB");
    // PAL MPEG-2 4:3, one AC-3 stream and one subpicture stream in the menus; the
    // same video and audio in the titles, without subpicture.
    assert_eq!(vts[0x100..0x104], [0x53, 0x00, 0, 1]);
    assert_eq!(vts[0x104..0x10c], [0x00, 0xc1, 0, 0, 0, 0, 0, 0]);
    assert_eq!(vts[0x155], 1);
    assert_eq!(vts[0x200..0x204], [0x53, 0x00, 0, 1]);
    assert_eq!(vts[0x255], 0);

    // The menu unit table: one language unit, English, with a root menu; 151 chains,
    // the last the root menu's entry.
    let ut = be32(vts, 0xd0) * SECTOR;
    assert_eq!(be16(vts, ut), 1);
    assert_eq!(vts[ut + 8..ut + 12], [b'e', b'n', 0, 0x80]);
    let pgcit = ut + be32(vts, ut + 12);
    assert_eq!(be16(vts, pgcit), 151);
    assert_eq!(vts[pgcit + 8], 0, "menu 1 is no entry");
    assert_eq!(vts[pgcit + 8 + 150 * 8], 0x83, "the root menu");

    // Menu 120: its whole program chain.
    let at = pgcit + be32(vts, pgcit + 8 + 119 * 8 + 4);
    let pgc = &vts[at..at + 0xec + 8 + 16 + 2 + 24 + 4];
    let mut expected = vec![0u8; 0xec];
    expected[2..8].copy_from_slice(&[1, 1, 0, 0, 0, 0x41]);
    expected[0x0c] = 0x80;
    expected[0x1c] = 0x80;
    for (i, colour) in [BLACK, 0x00eb_8080, 0x00b8_a51f]
        .into_iter()
        .chain([BLACK; 13])
        .enumerate()
    {
        expected[0xa4 + 4 * i..0xa8 + 4 * i].copy_from_slice(&colour.to_be_bytes());
    }
    expected[0xe4..0xec].copy_from_slice(&[0, 0xec, 0x01, 0x04, 0x01, 0x06, 0x01, 0x1e]);
    expected.extend_from_slice(&[0, 1, 0, 1, 0, 0, 0, 0x17]);
    expected.extend_from_slice(&[0x56, 0, 0, 0, 0x04, 0, 0, 0]);
    expected.extend_from_slice(&[0x20, 0x04, 0, 0, 0, 0, 0, 121]);
    expected.extend_from_slice(&[1, 0]);
    expected.extend_from_slice(&[0x02, 0, 0xff, 0, 0, 0, 0, 0x41]);
    expected.extend_from_slice(&(119u32 * 40).to_be_bytes());
    expected.extend_from_slice(&0u32.to_be_bytes());
    expected.extend_from_slice(&(119u32 * 40).to_be_bytes());
    expected.extend_from_slice(&(120u32 * 40 - 1).to_be_bytes());
    expected.extend_from_slice(&[0, 120, 0, 1]);
    assert_eq!(pgc, &expected[..]);

    // The menu cell addresses: 150 VOBs of one cell; the VOBU map: 150 VOBUs.
    let c_adt = be32(vts, 0xd8) * SECTOR;
    assert_eq!(be16(vts, c_adt), 150);
    assert_eq!(be32(vts, c_adt + 4), 8 + 150 * 12 - 1);
    let last = c_adt + 8 + 149 * 12;
    assert_eq!(
        vts[last..last + 12],
        [0, 150, 1, 0, 0, 0, 0x17, 0x48, 0, 0, 0x17, 0x6f]
    );
    let admap = be32(vts, 0xdc) * SECTOR;
    assert_eq!(be32(vts, admap), 4 + 150 * 4 - 1);
    assert_eq!(be32(vts, admap + 4 + 149 * 4), 149 * 40);

    // One title of one chapter; its time map has no entries.
    let ptt = be32(vts, 0xc8) * SECTOR;
    assert_eq!(
        vts[ptt..ptt + 16],
        [0, 1, 0, 0, 0, 0, 0, 0x0f, 0, 0, 0, 0x0c, 0, 1, 0, 1]
    );
    let tmapt = be32(vts, 0xd4) * SECTOR;
    assert_eq!(
        vts[tmapt..tmapt + 16],
        [0, 1, 0, 0, 0, 0, 0, 0x0f, 0, 0, 0, 0x0c, 1, 0, 0, 0]
    );
    let title_pgcit = be32(vts, 0xcc) * SECTOR;
    assert_eq!(vts[title_pgcit + 8], 0x81, "title 1");
}

#[test]
fn the_video_manager_points_at_each_titleset_and_its_title() {
    let layout = disc(VideoStandard::Ntsc, 150);
    let files = write(&layout).unwrap();
    let vmg = &files.video_manager;
    let vmg_sectors = vmg.len() / SECTOR;
    assert_eq!(&vmg[..12], b"DVDVIDEO-VMG");
    assert_eq!(be32(vmg, 0x0c), 2 * vmg_sectors - 1, "IFO and BUP, no VOB");
    assert_eq!(be32(vmg, 0x1c), vmg_sectors - 1);
    assert_eq!(be16(vmg, 0x3e), 2);
    assert_eq!(&vmg[0x40..0x4c], b"linking-disc");
    assert_eq!(be32(vmg, 0x84), 0x400, "first play");
    assert_eq!(be32(vmg, 0x80), 0x400 + 0xec + 8 + 8 - 1);
    assert_eq!(be32(vmg, 0xc0), 0, "no menu VOB");
    assert_eq!(vmg[0x100..0x102], [0x43, 0x00], "NTSC");
    // First play: one command, the jump to titleset 1's root menu.
    assert_eq!(
        vmg[0x400 + 0xec..0x400 + 0xec + 16],
        [
            0, 1, 0, 0, 0, 0, 0, 0x0f, 0x30, 0x06, 0, 0x01, 0x01, 0x83, 0, 0
        ]
    );

    let tt = be32(vmg, 0xc4) * SECTOR;
    let vts1 = files.titlesets[0].len() / SECTOR;
    let size1 = be32(&files.titlesets[0], 0x0c) + 1;
    assert_eq!(size1, 2 * vts1 + 6000 + 3);
    assert_eq!(vmg[tt..tt + 8], [0, 2, 0, 0, 0, 0, 0, 8 + 2 * 12 - 1]);
    let sector = |s: usize| u32::try_from(s).unwrap().to_be_bytes();
    let mut first = vec![0x3c, 1, 0, 1, 0, 0, 1, 1];
    first.extend_from_slice(&sector(2 * vmg_sectors));
    assert_eq!(vmg[tt + 8..tt + 20], first[..]);
    let mut second = vec![0x3c, 1, 0, 1, 0, 0, 2, 1];
    second.extend_from_slice(&sector(2 * vmg_sectors + size1));
    assert_eq!(vmg[tt + 20..tt + 32], second[..]);

    // The title menu, the video manager's one menu.
    let ut = be32(vmg, 0xc8) * SECTOR;
    assert_eq!(vmg[ut + 8..ut + 12], [b'e', b'n', 0, 0x80]);
    let pgcit = ut + be32(vmg, ut + 12);
    assert_eq!(vmg[pgcit..pgcit + 2], [0, 1]);
    assert_eq!(vmg[pgcit + 8], 0x82);

    // The titleset attributes copy each titleset's management table.
    let atrt = be32(vmg, 0xd0) * SECTOR;
    assert_eq!(be16(vmg, atrt), 2);
    let entry = atrt + be32(vmg, atrt + 8);
    assert_eq!(be32(vmg, entry), 0x307);
    assert_eq!(
        vmg[entry + 8..entry + 8 + 0x300],
        files.titlesets[0][0x100..0x400]
    );
}

fn refused(layout: &VideoTsLayout) -> LayoutError {
    write(layout).unwrap_err()
}

#[test]
fn layouts_that_do_not_fit_the_format_are_refused() {
    let base = disc(VideoStandard::Pal, 3);
    let menu_at = |pgc| PgcAt::TitlesetMenu { titleset: 1, pgc };

    let mut l = base.clone();
    l.titlesets[0].menus.pgcs[0].pre = vec![Instruction::Nop.into(); 128];
    assert_eq!(refused(&l), LayoutError::TooManyCommands(menu_at(1), 129));

    let mut l = base.clone();
    l.titlesets[0].menus.pgcs = vec![Pgc::commands(None, Vec::new()); 0x8000];
    l.titlesets[0].menus.vob_sectors = 0;
    l.titlesets[0].menus.vobus.clear();
    assert_eq!(
        refused(&l),
        LayoutError::TooManyPgcs {
            domain: DomainAt::TitlesetMenus(1),
            pgcs: 0x8000
        }
    );

    let mut l = base.clone();
    l.titlesets[0].menus.pgcs[1].entry = Some(MenuKind::Root);
    assert_eq!(
        refused(&l),
        LayoutError::DuplicateEntry {
            domain: DomainAt::TitlesetMenus(1),
            kind: MenuKind::Root
        }
    );

    let mut l = base.clone();
    l.titlesets[0].menus.pgcs[0].entry = Some(MenuKind::Title);
    assert_eq!(
        refused(&l),
        LayoutError::WrongEntry(menu_at(1), MenuKind::Title)
    );

    let mut l = base.clone();
    l.manager_menus[0].entry = Some(MenuKind::Root);
    assert_eq!(
        refused(&l),
        LayoutError::WrongEntry(PgcAt::ManagerMenu(1), MenuKind::Root)
    );

    let mut l = base.clone();
    l.titlesets[0].menus.pgcs[2].cells[0].last_sector = 120;
    assert!(matches!(refused(&l), LayoutError::BadCell { .. }));

    let mut l = base.clone();
    l.titlesets[0].menus.pgcs[1].cells[0].last_sector = 80;
    assert!(
        matches!(refused(&l), LayoutError::BadCell { .. }),
        "the cell runs into the next VOBU"
    );

    let mut l = base.clone();
    l.titlesets[0].menus.pgcs[1].cells[0].vob_id = 1;
    assert_eq!(
        refused(&l),
        LayoutError::CellAddresses {
            domain: DomainAt::TitlesetMenus(1),
            vob_id: 1,
            cell_id: 1
        }
    );

    let mut l = base.clone();
    l.titlesets[0].menus.vobus[0] = 1;
    assert_eq!(
        refused(&l),
        LayoutError::BadVobus(DomainAt::TitlesetMenus(1))
    );

    let mut l = base.clone();
    l.titlesets[0].menus.pgcs[0].cells[0].command = 1;
    assert_eq!(refused(&l), LayoutError::NoCellCommand(menu_at(1), 1));

    let mut l = base.clone();
    l.manager_menus[0].cells = base.titlesets[0].menus.pgcs[0].cells.clone();
    assert_eq!(
        refused(&l),
        LayoutError::ManagerCells(PgcAt::ManagerMenu(1))
    );

    let mut l = base.clone();
    l.first_play = vec![Link::Pgc(0).into()];
    assert!(matches!(
        refused(&l),
        LayoutError::Encode(PgcAt::FirstPlay, _)
    ));

    let mut l = base.clone();
    l.titlesets[0].titles.pgcs[0].cells[0].frames = 25;
    assert_eq!(
        refused(&l),
        LayoutError::LongTitle(
            PgcAt::Title {
                titleset: 1,
                pgc: 1
            },
            25
        )
    );

    let mut l = base.clone();
    l.titlesets[1].titles.pgcs.clear();
    assert_eq!(refused(&l), LayoutError::NoTitle(2));

    let mut l = base.clone();
    l.titlesets.clear();
    assert_eq!(refused(&l), LayoutError::Titlesets(0));

    let mut l = base;
    l.provider = "x".repeat(33);
    assert!(matches!(refused(&l), LayoutError::Provider(_)));
}
