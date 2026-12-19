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
//! titleset's first menu without one, and every such VOB has the same AC-3 frame of
//! silence, but a menu that holds a sound under its still has the sound in its place,
//! in VOBUs of sound only after the still's ([`MuxedVob::mux_held`]). A menu that plays
//! clips has a VOB for each, one after another, muxed as
//! motion VOBs with the clip's sound and the menu's buttons, if it has any; chains of a
//! titleset that would have the same VOB for a clip share the first's.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use ld_compile::{CompiledDisc, MenuRef};

use crate::error::{Error, IoContext, Result};
use crate::ifo::{SECTOR, write};
use crate::{
    DiscMedia, MotionStreams, MuxedVob, NativeProgram, NativeVob, NativeVobs, NavPack, VobStreams,
    menu_overlay, native_layout,
};

/// Which VOB of a disc.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum VobAt {
    /// A menu's.
    Menu(MenuRef),
    /// The VOB of a menu's clip, by the clip's index in the menu's list (counted from
    /// 0): its cell.
    Clip(MenuRef, usize),
    /// The title of a titleset (counted from 1).
    Title(u32),
}

impl fmt::Display for VobAt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VobAt::Menu(at) => write!(f, "the VOB of {at}"),
            VobAt::Clip(at, n) => write!(f, "the VOB of clip {} of {at}", n + 1),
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
    // Each titleset's VOBs, in order, are its VOBs 1, 2 and so on: one for each menu
    // with a still, and one for each clip of a menu that plays clips, but a clip whose
    // VOB an earlier chain of the titleset has already (`ld_compile::clip_vob`) plays
    // that one.
    let mut vob_ids = std::collections::BTreeMap::new();
    for (titleset, t) in program.titlesets.iter().zip(1u32..) {
        let mut list = Vec::new();
        let mut first_of = std::collections::BTreeMap::new();
        for (menu, m) in (1u32..).zip(&titleset.menus) {
            let at = MenuRef { titleset: t, menu };
            if !m.clips.is_empty() {
                for n in 0..m.clips.len() {
                    if let Some(vob) = ld_compile::clip_vob(m, n) {
                        if let Some(&earlier) = first_of.get(&vob) {
                            vobs.shared.insert((at, n), earlier);
                            continue;
                        }
                        first_of.insert(vob, (at, n));
                    }
                    list.push(VobAt::Clip(at, n));
                }
            } else if m.still.is_some() {
                list.push(VobAt::Menu(at));
            }
        }
        for (&at, id) in list.iter().zip(1u16..) {
            vob_ids.insert(at, id);
        }
        let path = dir.join(format!("VTS_{t:02}_0.VOB"));
        let written = write_vobs(&path, &list, &mut mux, &mut pending)?;
        let mut by_clip = std::collections::BTreeMap::new();
        for (at, vob) in list.into_iter().zip(written) {
            match at {
                VobAt::Menu(m) => {
                    vobs.menus.insert(m, vob);
                }
                VobAt::Clip(m, n) => {
                    by_clip.insert((m, n), vob);
                }
                VobAt::Title(_) => unreachable!("menus only"),
            }
        }
        for (menu, m) in (1u32..).zip(&titleset.menus) {
            let at = MenuRef { titleset: t, menu };
            for n in 0..m.clips.len() {
                let from = vobs.shared.get(&(at, n)).copied().unwrap_or((at, n));
                let vob = by_clip[&from].clone();
                if n == 0 {
                    vobs.menus.insert(at, vob);
                } else {
                    vobs.cells.entry(at).or_default().push(vob);
                }
            }
        }
        let path = dir.join(format!("VTS_{t:02}_1.VOB"));
        let written = write_vobs(&path, &[VobAt::Title(t)], &mut mux, &mut pending)?;
        vobs.titles.extend(written.into_iter().map(|vob| (t, vob)));
    }

    let native = native_layout(program, &vobs)?;
    write(&native.layout)?.write_to(dir)?;

    let mut file: Option<(&Path, File)> = None;
    for p in &pending {
        let (vob_id, commands) = match p.at {
            VobAt::Menu(m) | VobAt::Clip(m, _) => (
                vob_ids[&p.at],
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
            VobAt::Menu(m) => {
                let menu = program.menu(m).ok_or(Error::NoMenu(m))?;
                let overlay = menu_overlay(program, media, m)?;
                let Some(sound) = menu.sound else {
                    return MuxedVob::mux(&VobStreams {
                        standard: program.standard,
                        video: &still(m)?,
                        audio,
                        overlay: Some(&overlay),
                    })
                    .map_err(|source| Error::Mux { at, source });
                };
                let path = media.sounds.get(&sound.media).ok_or(Error::MissingSound {
                    at: m,
                    sound: sound.media.hash,
                })?;
                let audio = fs::read(path).at(path)?;
                return MuxedVob::mux_held(&MotionStreams {
                    standard: program.standard,
                    video: &still(m)?,
                    audio: &audio,
                    overlay: Some(&overlay),
                })
                .map_err(|source| Error::Mux { at, source });
            }
            VobAt::Clip(m, n) => {
                let menu = program.menu(m).ok_or(Error::NoMenu(m))?;
                let clip = menu.clips[n].media;
                let files = media.clips.get(&clip).ok_or(Error::MissingClip {
                    at: m,
                    clip: clip.hash,
                })?;
                let video = fs::read(&files.video).at(&files.video)?;
                let sound = match &files.sound {
                    Some(path) => fs::read(path).at(path)?,
                    None => Vec::new(),
                };
                let overlay = if menu.buttons.is_empty() {
                    None
                } else {
                    Some(menu_overlay(program, media, m)?)
                };
                return MuxedVob::mux_motion(&MotionStreams {
                    standard: program.standard,
                    video: &video,
                    audio: &sound,
                    overlay: overlay.as_ref(),
                })
                .map_err(|source| Error::Mux { at, source });
            }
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
