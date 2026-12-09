//! The authoring backend: a compiled disc and its media in, a `VIDEO_TS` directory out.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use ld_cache::{Cache, Digest, ExternalTool, StageRun};
use ld_compile::{CompiledDisc, MenuRef};
use ld_ir::{ButtonHint, ButtonId, Disc, MediaRef, SceneId};
use ld_media::{Overlay, OverlayButton};

use crate::error::{Error, IoContext, Result};
use crate::menu::{check, file_digest, menu_vob};
use crate::xml::{VOB_DIR, dvdauthor_xml, menu_vob_file, title_vob_file};

/// The media of a disc, resolved to files, and what the backend needs to know about
/// its buttons beyond the compiled program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscMedia {
    /// The encoded still (an MPEG-2 elementary stream holding one I-frame) of every
    /// still the program shows.
    pub stills: BTreeMap<MediaRef, PathBuf>,
    /// The hint of every button, by scene and IR button, which picks the glyph its
    /// highlight shows.
    pub hints: BTreeMap<(SceneId, ButtonId), ButtonHint>,
}

impl DiscMedia {
    /// The media of `disc`: the encoded `stills`, and the hints of its buttons.
    pub fn new(disc: &Disc, stills: BTreeMap<MediaRef, PathBuf>) -> Self {
        let hints = disc
            .scenes
            .iter()
            .flat_map(|s| s.buttons.iter().map(move |b| ((s.id, b.id), b.hint)))
            .collect();
        DiscMedia { stills, hints }
    }
}

/// The highlight overlay of the menu at `at` of `program`, its buttons drawn with the
/// hints of `media`.
pub fn menu_overlay(program: &CompiledDisc, media: &DiscMedia, at: MenuRef) -> Result<Overlay> {
    let menu = program.menu(at).ok_or(Error::NoMenu(at))?;
    let buttons =
        menu.buttons
            .iter()
            .map(|b| {
                let hint = media.hints.get(&(menu.scene, b.source)).copied().ok_or(
                    Error::MissingHint {
                        at,
                        scene: menu.scene,
                        button: b.source,
                    },
                )?;
                Ok(OverlayButton {
                    number: b.number,
                    rect: b.rect,
                    hint,
                    up: b.up,
                    down: b.down,
                    left: b.left,
                    right: b.right,
                })
            })
            .collect::<Result<Vec<_>>>()?;
    Overlay::new(program.standard, buttons).map_err(|source| Error::Overlay { at, source })
}

/// An authored `VIDEO_TS` directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoTs {
    /// The directory, holding the IFO, BUP and VOB files.
    pub dir: PathBuf,
    /// The cache key of the run that authored it.
    pub key: Digest,
}

/// An authoring backend.
pub trait Backend {
    /// Authors `program`, showing `media`, as a `VIDEO_TS` directory.
    fn author(&self, program: &CompiledDisc, media: &DiscMedia) -> Result<VideoTs>;
}

/// The cache stage that runs dvdauthor.
pub const STAGE: &str = "dvdauthor";

/// Bumped whenever `VIDEO_TS` changes for the same inputs and settings for a reason the
/// cache key does not otherwise see.
const STAGE_VERSION: u32 = 1;

/// The control file in the dvdauthor stage's entry.
pub const DVDAUTHOR_XML: &str = "dvdauthor.xml";

/// The `VIDEO_TS` directory in the dvdauthor stage's entry.
pub const VIDEO_TS: &str = "VIDEO_TS";

/// The pinned tools the dvdauthor backend runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DvdauthorTools {
    /// `ffmpeg`, which muxes the stills.
    pub ffmpeg: ExternalTool,
    /// `spumux`, which adds the highlight overlays.
    pub spumux: ExternalTool,
    /// `dvdauthor`, which writes `VIDEO_TS`.
    pub dvdauthor: ExternalTool,
}

/// Authors with `ffmpeg`, `spumux` and `dvdauthor`, keeping every intermediate in the
/// work cache.
///
/// 1. Each menu's VOB is built from its still and its highlight overlay by
///    [`menu_vob`](crate::menu_vob).
/// 2. The control file is written by [`dvdauthor_xml`](crate::dvdauthor_xml). Each
///    titleset's title shows the still of its first menu, without the overlay.
/// 3. dvdauthor runs in the entry being built, on the control file and the VOBs linked
///    (or copied) into it, with `SOURCE_DATE_EPOCH` set. The run is keyed on the
///    content of the control file and of every VOB, the epoch, and the dvdauthor
///    version. The entry keeps [`DVDAUTHOR_XML`] and [`VIDEO_TS`].
#[derive(Clone, Debug)]
pub struct DvdauthorBackend {
    cache: Cache,
    tools: DvdauthorTools,
    source_date_epoch: u64,
}

impl DvdauthorBackend {
    /// A backend that builds in `cache` with `tools`, running dvdauthor with
    /// `SOURCE_DATE_EPOCH` set to `source_date_epoch`.
    pub fn new(cache: Cache, tools: DvdauthorTools, source_date_epoch: u64) -> Self {
        DvdauthorBackend {
            cache,
            tools,
            source_date_epoch,
        }
    }
}

impl Backend for DvdauthorBackend {
    fn author(&self, program: &CompiledDisc, media: &DiscMedia) -> Result<VideoTs> {
        let xml = dvdauthor_xml(program)?;
        let DvdauthorTools {
            ffmpeg,
            spumux,
            dvdauthor,
        } = &self.tools;

        // Every VOB the control file names, by that name.
        let mut vobs: BTreeMap<String, PathBuf> = BTreeMap::new();
        for (at, menu) in program.menus() {
            let still = media.stills.get(&menu.still).ok_or(Error::MissingStill {
                at,
                still: menu.still.hash,
            })?;
            let overlay = menu_overlay(program, media, at)?;
            let built = menu_vob(&self.cache, ffmpeg, spumux, still, &overlay)?;
            if at.menu == 1 {
                vobs.insert(title_vob_file(at.titleset), built.still);
            }
            vobs.insert(menu_vob_file(at), built.menu);
        }

        let mut run = StageRun::new(STAGE, STAGE_VERSION)
            .input(DVDAUTHOR_XML, Digest::of_bytes(xml.as_bytes()))
            .setting("source_date_epoch", self.source_date_epoch.to_string())
            .external_tool(dvdauthor);
        for (name, path) in &vobs {
            run = run.input(name.clone(), file_digest(path)?);
        }
        let key = run.key();
        if let Some(entry) = self.cache.lookup(&run)? {
            return Ok(VideoTs {
                dir: entry.files_dir().join(VIDEO_TS),
                key,
            });
        }

        let pending = self.cache.begin(&run)?;
        let dir = pending.files_dir();
        let control = dir.join(DVDAUTHOR_XML);
        fs::write(&control, &xml).at(&control)?;
        for (name, path) in &vobs {
            link_or_copy(path, &dir.join(name))?;
        }
        let output = dvdauthor
            .clone()
            .with_source_date_epoch(self.source_date_epoch)
            .command()
            .current_dir(&dir)
            .args(["-o", ".", "-x", DVDAUTHOR_XML])
            .stdin(Stdio::null())
            .output();
        check(dvdauthor, &dir, output)?;
        // The VOBs are in the entries of their own stage.
        let vob_dir = dir.join(VOB_DIR);
        fs::remove_dir_all(&vob_dir).at(&vob_dir)?;
        let entry = pending.commit()?;
        Ok(VideoTs {
            dir: entry.files_dir().join(VIDEO_TS),
            key,
        })
    }
}

/// Hard-links `from` to `to`, or copies it where the file system cannot link, creating
/// the parent directory of `to`.
fn link_or_copy(from: &Path, to: &Path) -> Result<()> {
    let parent = to.parent().expect("a file in a directory");
    fs::create_dir_all(parent).at(parent)?;
    if fs::hard_link(from, to).is_err() {
        fs::copy(from, to).at(to)?;
    }
    Ok(())
}
