//! Writes a [`VideoTsLayout`] as IFO bytes.

use std::collections::BTreeMap;

use ld_compile::NavCommand;
use ld_compile::nav::{COMMAND_SIZE, MenuKind};
use ld_ir::VideoStandard;

use super::{
    Domain, DomainAt, IfoFiles, LayoutError, MAX_CELLS, MAX_COMMANDS, MAX_PGCS, MAX_TITLESETS, Pgc,
    PgcAt, SECTOR, Streams, TitlesetLayout, VideoTsLayout,
};

/// The size of a program chain's fixed part; its commands, program map and cells
/// follow.
pub(super) const PGC_HEADER: usize = 0xec;
/// Where the first-play program chain is in the video manager's IFO.
pub(super) const FIRST_PLAY_AT: usize = 0x400;
/// Where the attributes start in a management table, and how many bytes of them the
/// titleset attribute table copies.
pub(super) const ATTRIBUTES_AT: usize = 0x100;
pub(super) const ATTRIBUTES_LEN: usize = 0x300;
/// The specification version written: 1.1.
const SPECIFICATION: u8 = 0x11;
/// A title search pointer's playback type: jumps, links and calls may be anywhere.
pub(super) const TITLE_PLAYBACK_TYPE: u8 = 0x3c;
/// A cell's first flag byte: the system time clock restarts at the cell.
pub(super) const CELL_FLAGS: u8 = 0x02;
/// The time unit of the time maps, in seconds.
const TIME_UNIT: u8 = 1;
/// The language of the menus.
pub(super) const LANGUAGE: [u8; 2] = *b"en";

/// The IFO bytes of `layout`.
pub fn write(layout: &VideoTsLayout) -> Result<IfoFiles, LayoutError> {
    let count = layout.titlesets.len();
    if !(1..=MAX_TITLESETS).contains(&count) {
        return Err(LayoutError::Titlesets(count));
    }
    let titles: usize = layout.titlesets.iter().map(|t| t.titles.pgcs.len()).sum();
    if titles > MAX_TITLESETS {
        return Err(LayoutError::Titles(titles));
    }
    let mut titlesets = Vec::new();
    let mut sizes = Vec::new();
    for (titleset, t) in layout.titlesets.iter().zip(1..) {
        let (ifo, sectors) = titleset_ifo(layout.standard, titleset, t)?;
        titlesets.push(ifo);
        sizes.push(sectors);
    }
    let video_manager = manager_ifo(layout, &sizes)?;
    Ok(IfoFiles {
        video_manager,
        titlesets,
    })
}

/// Big-endian writes into a growing buffer.
#[derive(Default)]
struct Buf(Vec<u8>);

impl Buf {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }

    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }

    fn bytes(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }

    fn len(&self) -> usize {
        self.0.len()
    }
}

fn set16(bytes: &mut [u8], at: usize, v: u16) {
    bytes[at..at + 2].copy_from_slice(&v.to_be_bytes());
}

fn set32(bytes: &mut [u8], at: usize, v: u32) {
    bytes[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

/// A length or offset that the format holds in 16 or 32 bits; the limits checked
/// before keep every one in range.
fn n16(v: usize) -> u16 {
    u16::try_from(v).expect("checked against the format's limits")
}

fn n32(v: usize) -> u32 {
    u32::try_from(v).expect("checked against the format's limits")
}

fn sectors(bytes: usize) -> usize {
    bytes.div_ceil(SECTOR)
}

fn pad_to_sector(bytes: &mut Vec<u8>) {
    bytes.resize(sectors(bytes.len()) * SECTOR, 0);
}

/// Frames per second as the IFOs count them, and the time's frame-rate flag.
pub(crate) fn frame_rate(standard: VideoStandard) -> (u32, u8) {
    match standard {
        VideoStandard::Pal => (25, 0x40),
        VideoStandard::Ntsc => (30, 0xc0),
    }
}

fn bcd(v: u32) -> u8 {
    u8::try_from(((v / 10) % 10) << 4 | (v % 10)).expect("two digits")
}

/// `frames` as hours, minutes, seconds and frames in binary-coded decimal, with the
/// frame-rate flag.
pub(crate) fn time(frames: u32, standard: VideoStandard) -> [u8; 4] {
    let (rate, flag) = frame_rate(standard);
    let seconds = frames / rate;
    [
        bcd(seconds / 3600),
        bcd(seconds / 60 % 60),
        bcd(seconds % 60),
        flag | bcd(frames % rate),
    ]
}

/// The video attributes: MPEG-2, the standard, 4:3, full frame.
pub(super) fn video_attributes(standard: VideoStandard) -> [u8; 2] {
    match standard {
        VideoStandard::Pal => [0x53, 0x00],
        VideoStandard::Ntsc => [0x43, 0x00],
    }
}

/// An AC-3 stream: 48 kHz, one channel, no language.
pub(super) const AUDIO_ATTRIBUTES: [u8; 8] = [0x00, 0xc0, 0, 0, 0, 0, 0, 0];

/// The attributes of a domain at the start of `out`: video, the audio stream count
/// and attributes, and the subpicture stream count (whose attributes are all 0).
fn domain_attributes(out: &mut [u8], standard: VideoStandard, streams: Streams) {
    out[..2].copy_from_slice(&video_attributes(standard));
    if streams.audio {
        out[3] = 1;
        out[4..12].copy_from_slice(&AUDIO_ATTRIBUTES);
    }
    out[0x55] = u8::from(streams.subpicture);
}

/// A titleset's attributes, from `ATTRIBUTES_AT` in its management table: the menus'
/// then, 0x100 bytes on, the titles'.
fn titleset_attributes(standard: VideoStandard, t: &TitlesetLayout) -> [u8; ATTRIBUTES_LEN] {
    let mut out = [0; ATTRIBUTES_LEN];
    domain_attributes(&mut out, standard, t.menus.streams);
    domain_attributes(&mut out[0x100..], standard, t.titles.streams);
    out
}

/// The menu-existence bit of a language unit for an entry of `kind`.
pub(super) fn exists_bit(kind: MenuKind) -> u8 {
    match kind {
        MenuKind::Title | MenuKind::Root => 0x80,
        MenuKind::Subpicture => 0x40,
        MenuKind::Audio => 0x20,
        MenuKind::Angle => 0x10,
        MenuKind::Chapter => 0x08,
    }
}

/// A program chain's bytes. The subpicture stream is named only in chains with cells:
/// a chain of commands only shows nothing.
fn pgc_bytes(
    pgc: &Pgc,
    at: PgcAt,
    standard: VideoStandard,
    streams: Streams,
) -> Result<Vec<u8>, LayoutError> {
    let commands = pgc.command_count();
    if commands > MAX_COMMANDS {
        return Err(LayoutError::TooManyCommands(at, commands));
    }
    if pgc.cells.len() > MAX_CELLS {
        return Err(LayoutError::TooManyCells(at, pgc.cells.len()));
    }
    for cell in &pgc.cells {
        if usize::from(cell.command) > pgc.cell_commands.len() {
            return Err(LayoutError::NoCellCommand(at, cell.command));
        }
    }
    let cells = u8::try_from(pgc.cells.len()).expect("checked above");

    let mut b = vec![0u8; PGC_HEADER];
    b[2] = cells;
    b[3] = cells;
    let frames = pgc.cells.iter().map(|c| c.frames).sum();
    b[4..8].copy_from_slice(&time(frames, standard));
    if streams.audio {
        set16(&mut b, 0x0c, 0x8000);
    }
    if streams.subpicture && cells > 0 {
        set32(&mut b, 0x1c, 0x8000_0000);
    }
    set16(&mut b, 0xa0, pgc.go_up);
    for (i, colour) in pgc.palette.iter().enumerate() {
        set32(&mut b, 0xa4 + 4 * i, *colour);
    }
    let mut b = Buf(b);

    let mut offsets = [0u16; 4];
    if commands > 0 {
        offsets[0] = n16(b.len());
        b.u16(n16(pgc.pre.len()));
        b.u16(n16(pgc.post.len()));
        b.u16(n16(pgc.cell_commands.len()));
        b.u16(n16(8 + commands * COMMAND_SIZE - 1));
        for command in pgc.pre.iter().chain(&pgc.post).chain(&pgc.cell_commands) {
            b.bytes(&encode(command, at)?);
        }
    }
    if cells > 0 {
        offsets[1] = n16(b.len());
        for program in 1..=cells {
            b.u8(program);
        }
        if cells % 2 == 1 {
            b.u8(0);
        }
        offsets[2] = n16(b.len());
        for cell in &pgc.cells {
            b.u8(CELL_FLAGS);
            b.u8(0);
            b.u8(cell.still_time);
            b.u8(cell.command);
            b.bytes(&time(cell.frames, standard));
            b.u32(cell.first_sector);
            b.u32(0);
            b.u32(cell.last_vobu_start);
            b.u32(cell.last_sector);
        }
        offsets[3] = n16(b.len());
        for cell in &pgc.cells {
            b.u16(cell.vob_id);
            b.u8(0);
            b.u8(cell.cell_id);
        }
    }
    let mut b = b.0;
    for (i, offset) in offsets.into_iter().enumerate() {
        set16(&mut b, 0xe4 + 2 * i, offset);
    }
    Ok(b)
}

fn encode(command: &NavCommand, at: PgcAt) -> Result<[u8; COMMAND_SIZE], LayoutError> {
    command.encode().map_err(|e| LayoutError::Encode(at, e))
}

/// A program chain information table: a search pointer for each chain (its entry byte
/// and the offset of its bytes), then the chains.
fn pgcit(chains: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut b = Buf::default();
    let total = 8 + 8 * chains.len() + chains.iter().map(|(_, c)| c.len()).sum::<usize>();
    b.u16(n16(chains.len()));
    b.u16(0);
    b.u32(n32(total - 1));
    let mut offset = 8 + 8 * chains.len();
    for (entry, chain) in chains {
        b.u8(*entry);
        b.u8(0);
        b.u16(0);
        b.u32(n32(offset));
        offset += chain.len();
    }
    for (_, chain) in chains {
        b.bytes(chain);
    }
    b.0
}

/// A menu program chain information unit table: one language unit, with its
/// menu-existence bits, holding `pgcit`.
fn pgci_ut(exists: u8, pgcit: &[u8]) -> Vec<u8> {
    let mut b = Buf::default();
    b.u16(1);
    b.u16(0);
    b.u32(n32(16 + pgcit.len() - 1));
    b.bytes(&LANGUAGE);
    b.u8(0);
    b.u8(exists);
    b.u32(16);
    b.bytes(pgcit);
    b.0
}

/// The menu chains of a domain, as a menu program chain information unit table.
fn menu_table(
    domain: DomainAt,
    pgcs: &[Pgc],
    standard: VideoStandard,
    streams: Streams,
    at: impl Fn(usize) -> PgcAt,
) -> Result<Vec<u8>, LayoutError> {
    let manager = domain == DomainAt::ManagerMenus;
    let mut exists = 0;
    let mut seen = Vec::new();
    let mut chains = Vec::new();
    for (pgc, n) in pgcs.iter().zip(1..) {
        let mut entry = 0;
        if let Some(kind) = pgc.entry {
            if (kind == MenuKind::Title) != manager {
                return Err(LayoutError::WrongEntry(at(n), kind));
            }
            if seen.contains(&kind) {
                return Err(LayoutError::DuplicateEntry { domain, kind });
            }
            seen.push(kind);
            exists |= exists_bit(kind);
            entry = 0x80 | kind.code();
        }
        chains.push((entry, pgc_bytes(pgc, at(n), standard, streams)?));
    }
    Ok(pgci_ut(exists, &pgcit(&chains)))
}

/// The first and last sector of each cell, by VOB and cell number.
type CellAddresses = BTreeMap<(u16, u8), (u32, u32)>;

/// Checks the domain's VOBUs and cells, and gives the cell address table: each cell's
/// first and last sector by VOB and cell.
fn cell_addresses(
    domain: &Domain,
    at: DomainAt,
    pgc_at: impl Fn(usize) -> PgcAt,
) -> Result<CellAddresses, LayoutError> {
    let vobus = &domain.vobus;
    let rising = vobus.windows(2).all(|w| w[0] < w[1]);
    let fits = vobus.last().is_none_or(|&last| last < domain.vob_sectors);
    let starts = vobus.first().is_none_or(|&first| first == 0);
    if !rising || !fits || !starts || (domain.vob_sectors > 0) == vobus.is_empty() {
        return Err(LayoutError::BadVobus(at));
    }
    let mut cells = BTreeMap::new();
    for (pgc, n) in domain.pgcs.iter().zip(1..) {
        for c in &pgc.cells {
            let ordered = c.first_sector <= c.last_vobu_start && c.last_vobu_start <= c.last_sector;
            let on_vobus = vobus.binary_search(&c.first_sector).is_ok()
                && vobus.binary_search(&c.last_vobu_start).is_ok();
            let next_vobu = vobus
                .iter()
                .find(|&&v| v > c.last_vobu_start)
                .copied()
                .unwrap_or(domain.vob_sectors);
            if !ordered
                || !on_vobus
                || c.last_sector >= next_vobu
                || c.vob_id == 0
                || c.cell_id == 0
            {
                return Err(LayoutError::BadCell {
                    at: pgc_at(n),
                    vob_id: c.vob_id,
                    cell_id: c.cell_id,
                    vob_sectors: domain.vob_sectors,
                });
            }
            let address = (c.first_sector, c.last_sector);
            if *cells.entry((c.vob_id, c.cell_id)).or_insert(address) != address {
                return Err(LayoutError::CellAddresses {
                    domain: at,
                    vob_id: c.vob_id,
                    cell_id: c.cell_id,
                });
            }
        }
    }
    Ok(cells)
}

fn c_adt(cells: &CellAddresses) -> Vec<u8> {
    let mut vobs: Vec<u16> = cells.keys().map(|(vob, _)| *vob).collect();
    vobs.dedup();
    let mut b = Buf::default();
    b.u16(n16(vobs.len()));
    b.u16(0);
    b.u32(n32(8 + 12 * cells.len() - 1));
    for (&(vob, cell), &(first, last)) in cells {
        b.u16(vob);
        b.u8(cell);
        b.u8(0);
        b.u32(first);
        b.u32(last);
    }
    b.0
}

fn vobu_admap(vobus: &[u32]) -> Vec<u8> {
    let mut b = Buf::default();
    b.u32(n32(4 + 4 * vobus.len() - 1));
    for &v in vobus {
        b.u32(v);
    }
    b.0
}

fn check_domain_size(domain: &Domain, at: DomainAt) -> Result<(), LayoutError> {
    if domain.pgcs.len() > MAX_PGCS {
        return Err(LayoutError::TooManyPgcs {
            domain: at,
            pgcs: domain.pgcs.len(),
        });
    }
    Ok(())
}

/// Lays tables out one after another, each from a sector, after a first part of
/// `head` sectors: their sectors, counted from the start of the file.
fn place(head: usize, tables: &[&[u8]]) -> Vec<usize> {
    let mut at = head;
    tables
        .iter()
        .map(|t| {
            let here = at;
            at += sectors(t.len());
            here
        })
        .collect()
}

/// A titleset's IFO, and the number of sectors of the whole titleset: IFO, VOBs and
/// BUP.
fn titleset_ifo(
    standard: VideoStandard,
    t: &TitlesetLayout,
    titleset: usize,
) -> Result<(Vec<u8>, u32), LayoutError> {
    let menus_at = DomainAt::TitlesetMenus(titleset);
    let titles_at = DomainAt::Titles(titleset);
    let menu_at = |pgc| PgcAt::TitlesetMenu { titleset, pgc };
    let title_at = |pgc| PgcAt::Title { titleset, pgc };
    check_domain_size(&t.menus, menus_at)?;
    check_domain_size(&t.titles, titles_at)?;
    if t.titles.pgcs.is_empty() {
        return Err(LayoutError::NoTitle(titleset));
    }
    let (rate, _) = frame_rate(standard);

    // Chapter search pointers: one chapter per title, its first program.
    let titles = t.titles.pgcs.len();
    let mut ptt = Buf::default();
    ptt.u16(n16(titles));
    ptt.u16(0);
    ptt.u32(n32(8 + 8 * titles - 1));
    for i in 0..titles {
        ptt.u32(n32(8 + 4 * titles + 4 * i));
    }
    for title in 1..=titles {
        ptt.u16(n16(title));
        ptt.u16(1);
    }

    let mut chains = Vec::new();
    for (pgc, n) in t.titles.pgcs.iter().zip(1..) {
        if let Some(kind) = pgc.entry {
            return Err(LayoutError::WrongEntry(title_at(n), kind));
        }
        let frames: u32 = pgc.cells.iter().map(|c| c.frames).sum();
        if frames >= rate {
            return Err(LayoutError::LongTitle(title_at(n), frames));
        }
        let bytes = pgc_bytes(pgc, title_at(n), standard, t.titles.streams)?;
        chains.push((0x80 | u8::try_from(n).expect("at most 99 titles"), bytes));
    }
    let title_pgcit = pgcit(&chains);

    // Time maps: one per title, with no entries, as every title is shorter than the
    // time unit.
    let mut tmapt = Buf::default();
    tmapt.u16(n16(titles));
    tmapt.u16(0);
    tmapt.u32(n32(8 + 8 * titles - 1));
    for i in 0..titles {
        tmapt.u32(n32(8 + 4 * titles + 4 * i));
    }
    for _ in 0..titles {
        tmapt.u8(TIME_UNIT);
        tmapt.u8(0);
        tmapt.u16(0);
    }

    let has_menus = !t.menus.pgcs.is_empty();
    let menu_cells = cell_addresses(&t.menus, menus_at, menu_at)?;
    let title_cells = cell_addresses(&t.titles, titles_at, title_at)?;
    let menu_table = if has_menus {
        menu_table(menus_at, &t.menus.pgcs, standard, t.menus.streams, menu_at)?
    } else {
        Vec::new()
    };
    let (menu_c_adt, menu_admap) = if has_menus {
        (c_adt(&menu_cells), vobu_admap(&t.menus.vobus))
    } else {
        (Vec::new(), Vec::new())
    };
    let tables: [&[u8]; 8] = [
        &ptt.0,
        &title_pgcit,
        &menu_table,
        &tmapt.0,
        &menu_c_adt,
        &menu_admap,
        &c_adt(&title_cells),
        &vobu_admap(&t.titles.vobus),
    ];
    let places = place(1, &tables);
    let mut ifo = vec![0u8; SECTOR];
    for (table, &sector) in tables.iter().zip(&places) {
        if !table.is_empty() {
            ifo.resize(sector * SECTOR, 0);
            ifo.extend_from_slice(table);
        }
    }
    pad_to_sector(&mut ifo);

    let ifo_sectors = n32(sectors(ifo.len()));
    let menu_sectors = t.menus.vob_sectors;
    let title_sectors = t.titles.vob_sectors;
    let total = 2 * ifo_sectors + menu_sectors + title_sectors;
    ifo[..12].copy_from_slice(b"DVDVIDEO-VTS");
    set32(&mut ifo, 0x0c, total - 1);
    set32(&mut ifo, 0x1c, ifo_sectors - 1);
    ifo[0x21] = SPECIFICATION;
    set32(&mut ifo, 0x80, n32(SECTOR - 1));
    if menu_sectors > 0 {
        set32(&mut ifo, 0xc0, ifo_sectors);
    }
    if title_sectors > 0 {
        set32(&mut ifo, 0xc4, ifo_sectors + menu_sectors);
    }
    for (i, (table, &sector)) in tables.iter().zip(&places).enumerate() {
        if !table.is_empty() {
            set32(&mut ifo, 0xc8 + 4 * i, n32(sector));
        }
    }
    ifo[ATTRIBUTES_AT..ATTRIBUTES_AT + ATTRIBUTES_LEN]
        .copy_from_slice(&titleset_attributes(standard, t));
    Ok((ifo, total))
}

/// The video manager's IFO, for titlesets of `sizes` sectors each.
fn manager_ifo(layout: &VideoTsLayout, sizes: &[u32]) -> Result<Vec<u8>, LayoutError> {
    let standard = layout.standard;
    if layout.provider.len() > 32 {
        return Err(LayoutError::Provider(layout.provider.clone()));
    }
    let first_play = Pgc::commands(None, layout.first_play.clone());
    let first_play = Pgc {
        palette: [0; 16],
        ..first_play
    };
    let first_play = pgc_bytes(&first_play, PgcAt::FirstPlay, standard, Streams::default())?;

    let manager = DomainAt::ManagerMenus;
    if layout.manager_menus.len() > MAX_PGCS {
        return Err(LayoutError::TooManyPgcs {
            domain: manager,
            pgcs: layout.manager_menus.len(),
        });
    }
    for (pgc, n) in layout.manager_menus.iter().zip(1..) {
        if !pgc.cells.is_empty() {
            return Err(LayoutError::ManagerCells(PgcAt::ManagerMenu(n)));
        }
    }
    let menu_table = if layout.manager_menus.is_empty() {
        Vec::new()
    } else {
        menu_table(
            manager,
            &layout.manager_menus,
            standard,
            Streams::default(),
            PgcAt::ManagerMenu,
        )?
    };

    let titles: usize = layout.titlesets.iter().map(|t| t.titles.pgcs.len()).sum();
    let tt_srpt_len = 8 + 12 * titles;
    let count = layout.titlesets.len();
    let mut atrt = Buf::default();
    let entry = 8 + ATTRIBUTES_LEN;
    atrt.u16(n16(count));
    atrt.u16(0);
    atrt.u32(n32(8 + 4 * count + entry * count - 1));
    for i in 0..count {
        atrt.u32(n32(8 + 4 * count + entry * i));
    }
    for t in &layout.titlesets {
        atrt.u32(n32(entry - 1));
        atrt.u32(0);
        atrt.bytes(&titleset_attributes(standard, t));
    }
    let empty_c_adt = c_adt(&BTreeMap::new());
    let empty_admap = vobu_admap(&[]);

    // The title search pointers' size is known before the sectors they hold.
    let head = sectors(FIRST_PLAY_AT + first_play.len());
    let placeholder = vec![0u8; tt_srpt_len];
    let tables: [&[u8]; 5] = [
        &placeholder,
        &menu_table,
        &atrt.0,
        &empty_c_adt,
        &empty_admap,
    ];
    let places = place(head, &tables);
    let ifo_sectors = n32(places[4] + sectors(empty_admap.len()));
    let manager_sectors = 2 * ifo_sectors;

    let mut tt_srpt = Buf::default();
    tt_srpt.u16(n16(titles));
    tt_srpt.u16(0);
    tt_srpt.u32(n32(tt_srpt_len - 1));
    let mut start = manager_sectors;
    for ((t, size), titleset) in layout.titlesets.iter().zip(sizes).zip(1u8..) {
        for title in 1..=t.titles.pgcs.len() {
            tt_srpt.u8(TITLE_PLAYBACK_TYPE);
            tt_srpt.u8(1);
            tt_srpt.u16(1);
            tt_srpt.u16(0);
            tt_srpt.u8(titleset);
            tt_srpt.u8(u8::try_from(title).expect("at most 99 titles"));
            tt_srpt.u32(start);
        }
        start += size;
    }
    let tables: [&[u8]; 5] = [&tt_srpt.0, &menu_table, &atrt.0, &empty_c_adt, &empty_admap];

    let mut ifo = vec![0u8; FIRST_PLAY_AT];
    ifo.extend_from_slice(&first_play);
    for (table, &sector) in tables.iter().zip(&places) {
        if !table.is_empty() {
            ifo.resize(sector * SECTOR, 0);
            ifo.extend_from_slice(table);
        }
    }
    pad_to_sector(&mut ifo);
    debug_assert_eq!(sectors(ifo.len()), ifo_sectors as usize);

    ifo[..12].copy_from_slice(b"DVDVIDEO-VMG");
    set32(&mut ifo, 0x0c, manager_sectors - 1);
    set32(&mut ifo, 0x1c, ifo_sectors - 1);
    ifo[0x21] = SPECIFICATION;
    set16(&mut ifo, 0x26, 1);
    set16(&mut ifo, 0x28, 1);
    ifo[0x2a] = 1;
    set16(&mut ifo, 0x3e, n16(count));
    ifo[0x40..0x40 + layout.provider.len()].copy_from_slice(layout.provider.as_bytes());
    set32(&mut ifo, 0x80, n32(FIRST_PLAY_AT + first_play.len() - 1));
    set32(&mut ifo, 0x84, n32(FIRST_PLAY_AT));
    // Table pointers from 0xc4: the menu VOB (none) is at 0xc0, the parental
    // management table (none) at 0xcc and the text data (none) at 0xd4.
    for (field, (table, &sector)) in [0xc4, 0xc8, 0xd0, 0xd8, 0xdc]
        .into_iter()
        .zip(tables.iter().zip(&places))
    {
        if !table.is_empty() {
            set32(&mut ifo, field, n32(sector));
        }
    }
    ifo[ATTRIBUTES_AT..ATTRIBUTES_AT + 2].copy_from_slice(&video_attributes(standard));
    Ok(ifo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_binary_coded_decimal_with_the_frame_rate() {
        assert_eq!(time(1, VideoStandard::Pal), [0, 0, 0, 0x41]);
        assert_eq!(time(1, VideoStandard::Ntsc), [0, 0, 0, 0xc1]);
        assert_eq!(
            time(25 * 3723 + 24, VideoStandard::Pal),
            [0x01, 0x02, 0x03, 0x64]
        );
        assert_eq!(time(30 * 59 + 29, VideoStandard::Ntsc), [0, 0, 0x59, 0xe9]);
    }
}
