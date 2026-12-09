//! Reads IFO bytes back into a [`VideoTsLayout`].
//!
//! The reader takes what the writer writes and the same tables from other authoring
//! tools; it keeps only what the layout describes, so writing what it reads gives the
//! writer's bytes, whatever wrote the IFOs first.

use ld_compile::NavCommand;
use ld_compile::nav::{COMMAND_SIZE, MenuKind};
use ld_ir::VideoStandard;
use thiserror::Error;

use super::write::ATTRIBUTES_AT;
use super::{Cell, Domain, Pgc, SECTOR, Streams, TitlesetLayout, VideoTsLayout};

/// Why IFO bytes could not be read.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[error("{file}: {what}")]
pub struct ReadError {
    /// The IFO: `VIDEO_TS` or `VTS_nn_0`.
    pub file: String,
    /// What is wrong.
    pub what: String,
}

/// The layout the IFO bytes `video_manager` and `titlesets` (titleset 1 first)
/// describe.
pub fn read(video_manager: &[u8], titlesets: &[Vec<u8>]) -> Result<VideoTsLayout, ReadError> {
    let vmg = Ifo {
        bytes: video_manager,
        name: "VIDEO_TS".to_owned(),
    };
    vmg.expect(
        &vmg.slice(0, 12)? == b"DVDVIDEO-VMG",
        "not a video manager IFO",
    )?;
    let count = usize::from(vmg.u16(0x3e)?);
    vmg.expect(
        count == titlesets.len(),
        &format!("{count} titlesets, but {} IFOs", titlesets.len()),
    )?;

    let mut standard = None;
    let mut layout_titlesets = Vec::new();
    for (bytes, n) in titlesets.iter().zip(1..) {
        let ifo = Ifo {
            bytes,
            name: format!("VTS_{n:02}_0"),
        };
        let (titleset, s) = ifo.titleset()?;
        standard.get_or_insert(s);
        layout_titlesets.push(titleset);
    }
    let standard = standard.ok_or_else(|| vmg.error("no titleset"))?;

    let provider = vmg.slice(0x40, 32)?;
    let end = provider.iter().position(|&b| b == 0).unwrap_or(32);
    let provider = String::from_utf8(provider[..end].to_vec())
        .map_err(|_| vmg.error("the provider identifier is not UTF-8"))?;
    let first_play = vmg.pgc(vmg.u32(0x84)? as usize)?.pre;
    let manager_menus = match vmg.u32(0xc8)? {
        0 => Vec::new(),
        sector => vmg.menu_pgcs(sector)?,
    };
    Ok(VideoTsLayout {
        standard,
        provider,
        first_play,
        manager_menus,
        titlesets: layout_titlesets,
    })
}

struct Ifo<'a> {
    bytes: &'a [u8],
    name: String,
}

impl Ifo<'_> {
    fn error(&self, what: &str) -> ReadError {
        ReadError {
            file: self.name.clone(),
            what: what.to_owned(),
        }
    }

    fn expect(&self, ok: bool, what: &str) -> Result<(), ReadError> {
        if ok { Ok(()) } else { Err(self.error(what)) }
    }

    fn slice(&self, at: usize, len: usize) -> Result<&[u8], ReadError> {
        self.bytes
            .get(
                at..at
                    .checked_add(len)
                    .ok_or_else(|| self.error("bad offset"))?,
            )
            .ok_or_else(|| self.error(&format!("ends before byte {:#x}", at + len)))
    }

    fn u8(&self, at: usize) -> Result<u8, ReadError> {
        Ok(self.slice(at, 1)?[0])
    }

    fn u16(&self, at: usize) -> Result<u16, ReadError> {
        let b = self.slice(at, 2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32(&self, at: usize) -> Result<u32, ReadError> {
        let b = self.slice(at, 4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// The titleset this IFO describes, and the standard of its menu video.
    fn titleset(&self) -> Result<(TitlesetLayout, VideoStandard), ReadError> {
        self.expect(&self.slice(0, 12)? == b"DVDVIDEO-VTS", "not a titleset IFO")?;
        let standard = match (self.u8(ATTRIBUTES_AT)? >> 4) & 3 {
            0 => VideoStandard::Ntsc,
            1 => VideoStandard::Pal,
            _ => return Err(self.error("the video is neither NTSC nor PAL")),
        };
        let total = self.u32(0x0c)? + 1;
        let ifo_sectors = self.u32(0x1c)? + 1;
        let menu_vob = self.u32(0xc0)?;
        let title_vob = self.u32(0xc4)?;
        let vob_end = total - ifo_sectors;
        let menu_sectors = match (menu_vob, title_vob) {
            (0, _) => 0,
            (m, 0) => vob_end - m,
            (m, t) => t - m,
        };
        let title_sectors = if title_vob == 0 {
            0
        } else {
            vob_end - title_vob
        };

        let streams = |at: usize| -> Result<Streams, ReadError> {
            Ok(Streams {
                audio: self.u8(at + 3)? > 0,
                subpicture: self.u8(at + 0x55)? > 0,
            })
        };
        let menus = Domain {
            pgcs: match self.u32(0xd0)? {
                0 => Vec::new(),
                sector => self.menu_pgcs(sector)?,
            },
            vob_sectors: menu_sectors,
            vobus: self.vobus(self.u32(0xdc)?)?,
            streams: streams(ATTRIBUTES_AT)?,
        };
        let pgcit = self.u32(0xcc)? as usize * SECTOR;
        let titles = Domain {
            pgcs: self.pgcit(pgcit)?.into_iter().map(|(_, pgc)| pgc).collect(),
            vob_sectors: title_sectors,
            vobus: self.vobus(self.u32(0xe4)?)?,
            streams: streams(ATTRIBUTES_AT + 0x100)?,
        };
        Ok((TitlesetLayout { menus, titles }, standard))
    }

    /// The VOBU map at `sector`, or none if it is 0.
    fn vobus(&self, sector: u32) -> Result<Vec<u32>, ReadError> {
        if sector == 0 {
            return Ok(Vec::new());
        }
        let at = sector as usize * SECTOR;
        let count = (self.u32(at)? as usize + 1).saturating_sub(4) / 4;
        (0..count).map(|i| self.u32(at + 4 + 4 * i)).collect()
    }

    /// The menu chains of the first language unit of the unit table at `sector`.
    fn menu_pgcs(&self, sector: u32) -> Result<Vec<Pgc>, ReadError> {
        let at = sector as usize * SECTOR;
        self.expect(self.u16(at)? >= 1, "a menu table without a language unit")?;
        let pgcit = at + self.u32(at + 12)? as usize;
        self.pgcit(pgcit)?
            .into_iter()
            .map(|(entry, mut pgc)| {
                if entry & 0x80 != 0 {
                    pgc.entry = Some(
                        MenuKind::from_code(entry & 0x0f)
                            .ok_or_else(|| self.error("an entry of no kind of menu"))?,
                    );
                }
                Ok(pgc)
            })
            .collect()
    }

    /// The chains of the information table at byte `at`, each with its entry byte.
    fn pgcit(&self, at: usize) -> Result<Vec<(u8, Pgc)>, ReadError> {
        (0..usize::from(self.u16(at)?))
            .map(|i| {
                let srp = at + 8 + 8 * i;
                let entry = self.u8(srp)?;
                Ok((entry, self.pgc(at + self.u32(srp + 4)? as usize)?))
            })
            .collect()
    }

    /// The chain at byte `at`.
    fn pgc(&self, at: usize) -> Result<Pgc, ReadError> {
        let cells = usize::from(self.u8(at + 3)?);
        let mut palette = [0; 16];
        for (i, colour) in palette.iter_mut().enumerate() {
            *colour = self.u32(at + 0xa4 + 4 * i)?;
        }
        let mut pgc = Pgc {
            entry: None,
            pre: Vec::new(),
            post: Vec::new(),
            cell_commands: Vec::new(),
            cells: Vec::new(),
            palette,
            go_up: self.u16(at + 0xa0)?,
        };
        let commands = usize::from(self.u16(at + 0xe4)?);
        if commands != 0 {
            let table = at + commands;
            let counts = [self.u16(table)?, self.u16(table + 2)?, self.u16(table + 4)?];
            let mut next = table + 8;
            for (list, count) in [&mut pgc.pre, &mut pgc.post, &mut pgc.cell_commands]
                .into_iter()
                .zip(counts)
            {
                for _ in 0..count {
                    let bytes: [u8; COMMAND_SIZE] =
                        self.slice(next, COMMAND_SIZE)?.try_into().expect("8 bytes");
                    list.push(
                        NavCommand::decode(bytes)
                            .map_err(|e| self.error(&format!("at byte {next:#x}: {e}")))?,
                    );
                    next += COMMAND_SIZE;
                }
            }
        }
        if cells > 0 {
            let playback = at + usize::from(self.u16(at + 0xe8)?);
            let position = at + usize::from(self.u16(at + 0xea)?);
            for i in 0..cells {
                let p = playback + 24 * i;
                let q = position + 4 * i;
                pgc.cells.push(Cell {
                    vob_id: self.u16(q)?,
                    cell_id: self.u8(q + 3)?,
                    first_sector: self.u32(p + 8)?,
                    last_vobu_start: self.u32(p + 16)?,
                    last_sector: self.u32(p + 20)?,
                    frames: self.frames(p + 4)?,
                    still_time: self.u8(p + 2)?,
                    command: self.u8(p + 3)?,
                });
            }
        }
        Ok(pgc)
    }

    /// The time at `at` in frames.
    fn frames(&self, at: usize) -> Result<u32, ReadError> {
        let b = self.slice(at, 4)?;
        let rate = match b[3] >> 6 {
            1 => 25,
            3 => 30,
            _ => return Err(self.error(&format!("a time without a frame rate at {at:#x}"))),
        };
        let bcd = |v: u8| u32::from(v >> 4) * 10 + u32::from(v & 0x0f);
        let seconds = bcd(b[0]) * 3600 + bcd(b[1]) * 60 + bcd(b[2]);
        Ok(seconds * rate + bcd(b[3] & 0x3f))
    }
}
