//! A whole `VIDEO_TS` directory written natively: the muxed VOBs and the IFOs that
//! point into them.
//!
//! [`write_native`] muxes every VOB ([`MuxedVob`]) and writes it out with its NAV packs
//! still empty, so that only one VOB is in memory at a time; then lays the program out
//! with the VOBs' addresses ([`native_layout`]), writes the IFOs and BUPs, and puts
//! every NAV pack in place with its sector, VOB ID and button commands. Menu `m` of a
//! titleset is VOB `m` of `VTS_nn_0.VOB`, the menus' VOBs following each other in menu
//! order; the titleset's title is VOB 1 of `VTS_nn_1.VOB`.
//!
//! [`author_native`] does this for a compiled disc and its media: each menu shows its
//! still with its highlight overlay ([`menu_overlay`]), each title the still of its
//! titleset's first menu without one, and every VOB has the same AC-3 frame of
//! silence.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use ld_compile::{CompiledDisc, MenuRef};

use crate::error::{Error, IoContext, Result};
use crate::ifo::{SECTOR, write};
use crate::{
    DiscMedia, MuxedVob, NativeProgram, NativeVob, NativeVobs, NavPack, VobStreams, menu_overlay,
    native_layout,
};

/// Which VOB of a disc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VobAt {
    /// A menu's.
    Menu(MenuRef),
    /// The title of a titleset (counted from 1).
    Title(u32),
}

impl fmt::Display for VobAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VobAt::Menu(at) => write!(f, "the VOB of {at}"),
            VobAt::Title(t) => write!(f, "the title VOB of titleset {t}"),
        }
    }
}

/// A NAV pack written empty, to be placed once the layout is known.
struct Pending {
    at: VobAt,
    path: PathBuf,
    /// The NAV pack's sector in its domain's VOB.
    sector: u32,
    nav: NavPack,
}

/// Writes the VOBs of `list`, muxed with `mux`, one after another into a new file at
/// `path`, their NAV packs empty, and returns where each VOB puts its pieces.
fn write_vobs(
    path: &Path,
    list: &[VobAt],
    mux: &mut impl FnMut(VobAt) -> Result<MuxedVob>,
    pending: &mut Vec<Pending>,
) -> Result<Vec<NativeVob>> {
    let mut out = BufWriter::new(File::create(path).at(path)?);
    let mut first_sector = 0;
    let mut vobs = Vec::new();
    for &at in list {
        let muxed = mux(at)?;
        out.write_all(muxed.packs()).at(path)?;
        for (offset, nav) in muxed.navs() {
            pending.push(Pending {
                at,
                path: path.to_owned(),
                sector: first_sector + offset,
                nav: nav.clone(),
            });
        }
        first_sector += muxed.vob().sectors;
        vobs.push(muxed.vob().clone());
    }
    out.flush().at(path)?;
    Ok(vobs)
}

/// Writes `program` into `dir` (which must exist) as `VIDEO_TS`, muxing the VOB of each
/// menu and title with `mux`, and returns the layout of the IFOs.
pub fn write_native(
    dir: &Path,
    program: &CompiledDisc,
    mut mux: impl FnMut(VobAt) -> Result<MuxedVob>,
) -> Result<NativeProgram> {
    let mut vobs = NativeVobs::default();
    let mut pending = Vec::new();
    for (titleset, t) in program.titlesets.iter().zip(1u32..) {
        let menus: Vec<MenuRef> = (1u32..)
            .zip(&titleset.menus)
            .filter(|(_, m)| m.still.is_some())
            .map(|(menu, _)| MenuRef { titleset: t, menu })
            .collect();
        let list: Vec<VobAt> = menus.iter().copied().map(VobAt::Menu).collect();
        let path = dir.join(format!("VTS_{t:02}_0.VOB"));
        let written = write_vobs(&path, &list, &mut mux, &mut pending)?;
        vobs.menus.extend(menus.into_iter().zip(written));
        let path = dir.join(format!("VTS_{t:02}_1.VOB"));
        let written = write_vobs(&path, &[VobAt::Title(t)], &mut mux, &mut pending)?;
        vobs.titles.extend(written.into_iter().map(|vob| (t, vob)));
    }

    let native = native_layout(program, &vobs)?;
    write(&native.layout)?.write_to(dir)?;

    // Each titleset's menus with a still are its VOBs 1, 2 and so on, in order.
    let mut vob_ids = std::collections::BTreeMap::new();
    for p in &pending {
        if let VobAt::Menu(m) = p.at {
            let next = vob_ids
                .range(
                    MenuRef {
                        titleset: m.titleset,
                        menu: 0,
                    }..m,
                )
                .count();
            vob_ids.insert(m, u16::try_from(next + 1).unwrap_or(u16::MAX));
        }
    }
    let mut file: Option<(&Path, File)> = None;
    for p in &pending {
        let (vob_id, commands) = match p.at {
            VobAt::Menu(m) => (
                vob_ids[&m],
                native.buttons.get(&m).map_or(&[][..], Vec::as_slice),
            ),
            VobAt::Title(_) => (1, &[][..]),
        };
        let nav = p
            .nav
            .place(p.sector, vob_id, commands)
            .map_err(|source| Error::Mux { at: p.at, source })?;
        if file.as_ref().is_none_or(|(path, _)| *path != p.path) {
            let opened = OpenOptions::new().write(true).open(&p.path).at(&p.path)?;
            file = Some((&p.path, opened));
        }
        let (_, out) = file.as_mut().expect("just opened");
        let offset = u64::from(p.sector) * SECTOR as u64;
        out.seek(SeekFrom::Start(offset)).at(&p.path)?;
        out.write_all(&nav).at(&p.path)?;
    }
    Ok(native)
}

/// Writes `program` showing `media` into `dir` (which must exist) as `VIDEO_TS`, every
/// VOB with the AC-3 frame `audio`, and returns the layout of the IFOs.
pub fn author_native(
    dir: &Path,
    program: &CompiledDisc,
    media: &DiscMedia,
    audio: &[u8],
) -> Result<NativeProgram> {
    let still = |at: MenuRef| -> Result<Vec<u8>> {
        let menu = program.menu(at).ok_or(Error::NoMenu(at))?;
        let still = menu.still.ok_or(Error::NoStill(at))?;
        let path = media.stills.get(&still).ok_or(Error::MissingStill {
            at,
            still: still.hash,
        })?;
        fs::read(path).at(path)
    };
    write_native(dir, program, |at| {
        let (video, overlay) = match at {
            VobAt::Menu(m) => (still(m)?, Some(menu_overlay(program, media, m)?)),
            VobAt::Title(titleset) => (still(first_still(program, titleset)?)?, None),
        };
        MuxedVob::mux(&VobStreams {
            standard: program.standard,
            video: &video,
            audio,
            overlay: overlay.as_ref(),
        })
        .map_err(|source| Error::Mux { at, source })
    })
}

/// The first menu of `titleset` with a still.
pub(crate) fn first_still(program: &CompiledDisc, titleset: u32) -> Result<MenuRef> {
    program
        .menus()
        .find(|(at, m)| at.titleset == titleset && m.still.is_some())
        .map(|(at, _)| at)
        .ok_or(Error::NoStillInTitleset(titleset))
}
