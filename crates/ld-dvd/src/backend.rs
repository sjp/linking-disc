//! The authoring backend: a compiled disc and its media in, a `VIDEO_TS` directory out.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use ld_cache::{Cache, Digest, ExternalTool, StageRun};
use ld_compile::{CompiledDisc, MenuRef, SKIP};
use ld_ir::{ButtonHint, ButtonId, Disc, MediaRef, SceneId};
use ld_media::{Overlay, OverlayButton};

use crate::error::{Error, IoContext, Result};
use crate::menu::{check, file_digest, menu_vob};
use crate::native_video_ts::{VobAt, author_native, first_still};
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
    /// The encoded video and sound of every clip the program plays.
    pub clips: BTreeMap<MediaRef, ClipMedia>,
    /// The encoded sound (AC-3 frames, as `ld_media::encode_sound` writes them) of
    /// every sound a menu holds under its still.
    pub sounds: BTreeMap<MediaRef, PathBuf>,
}

/// A clip's encoded streams.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipMedia {
    /// The clip: an MPEG-2 elementary stream, as `ld_media::encode_clip` writes it.
    pub video: PathBuf,
    /// Its sound: AC-3 frames, as `ld_media::encode_sound` writes them; none for a
    /// silent clip.
    pub sound: Option<PathBuf>,
}

impl DiscMedia {
    /// The media of `disc`: the encoded `stills`, and the hints of its buttons.
    pub fn new(disc: &Disc, stills: BTreeMap<MediaRef, PathBuf>) -> Self {
        let hints = disc
            .scenes
            .iter()
            .flat_map(|s| s.buttons.iter().map(move |b| ((s.id, b.id), b.hint)))
            .collect();
        DiscMedia {
            stills,
            hints,
            clips: BTreeMap::new(),
            sounds: BTreeMap::new(),
        }
    }
}

/// The highlight overlay of the menu at `at` of `program`, its buttons drawn with the
/// hints of `media`. The buttons of the disc's own screens (the title and pause menus)
/// are items of a list, with no move to hint at, and the button that skips a scene's
/// clips has none either: they get the outline and no glyph ([`ButtonHint::Other`]).
pub fn menu_overlay(program: &CompiledDisc, media: &DiscMedia, at: MenuRef) -> Result<Overlay> {
    let menu = program.menu(at).ok_or(Error::NoMenu(at))?;
    let buttons = menu
        .buttons
        .iter()
        .map(|b| {
            let hint = if menu.scene.is_screen() || b.source == SKIP {
                Some(ButtonHint::Other)
            } else {
                media.hints.get(&(menu.scene, b.source)).copied()
            };
            let hint = hint.ok_or(Error::MissingHint {
                at,
                scene: menu.scene,
                button: b.source,
            })?;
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
        if let Some((at, _)) = program.menus().find(|(_, m)| !m.clips.is_empty()) {
            return Err(Error::Clips(at));
        }
        if let Some((at, _)) = program.menus().find(|(_, m)| m.sound.is_some()) {
            return Err(Error::Sound(at));
        }
        let xml = dvdauthor_xml(program)?;
        let DvdauthorTools {
            ffmpeg,
            spumux,
            dvdauthor,
        } = &self.tools;

        // Every VOB the control file names, by that name.
        let mut vobs: BTreeMap<String, PathBuf> = BTreeMap::new();
        for (at, menu) in program.menus() {
            let Some(still) = menu.still else {
                continue;
            };
            let path = media.stills.get(&still).ok_or(Error::MissingStill {
                at,
                still: still.hash,
            })?;
            let overlay = menu_overlay(program, media, at)?;
            let built = menu_vob(&self.cache, ffmpeg, spumux, path, &overlay)?;
            if first_still(program, at.titleset)? == at {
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

/// The cache stage that authors natively.
pub const NATIVE_STAGE: &str = "author";

/// Bumped whenever the natively authored `VIDEO_TS` changes for the same inputs for a
/// reason the cache key does not otherwise see, such as a change to the muxer or the
/// IFO writer.
const NATIVE_STAGE_VERSION: u32 = 2;

/// Authors natively, without dvdauthor or spumux ([`author_native`]): the pinned
/// `ffmpeg` only encodes the one AC-3 frame of silence every VOB holds, in a stage of
/// its own.
///
/// `VIDEO_TS` is one run of the [`NATIVE_STAGE`] stage, keyed on the program, the
/// content of every still, the subpicture of every menu's overlay (its unit, palette,
/// colours and display area) and the frame of silence, and on a disc that has them the
/// content of every clip and of every sound held under a still. The entry keeps
/// [`VIDEO_TS`].
#[derive(Clone, Debug)]
pub struct NativeBackend {
    cache: Cache,
    ffmpeg: ExternalTool,
}

impl NativeBackend {
    /// A backend that builds in `cache`, encoding the silence with `ffmpeg`.
    pub fn new(cache: Cache, ffmpeg: ExternalTool) -> Self {
        NativeBackend { cache, ffmpeg }
    }
}

impl Backend for NativeBackend {
    fn author(&self, program: &CompiledDisc, media: &DiscMedia) -> Result<VideoTs> {
        let silence = ld_media::encode_silence(&self.cache, &self.ffmpeg)?;

        // One line per still and per menu, in order, folded into one digest each.
        let mut stills = Vec::new();
        for (still, path) in &media.stills {
            stills.push(format!("{} {}", still.hash, file_digest(path)?));
        }
        let mut overlays = Vec::new();
        for (at, menu) in program.menus() {
            if menu.still.is_none() && menu.buttons.is_empty() {
                continue;
            }
            let sub = menu_overlay(program, media, at)?
                .subpicture()
                .map_err(|source| Error::Mux {
                    at: VobAt::Menu(at),
                    source: source.into(),
                })?;
            let a = sub.area;
            let palette: Vec<String> = sub.palette.iter().map(|c| format!("{c:06x}")).collect();
            overlays.push(format!(
                "{} {}: {} {} {} {} {} {:08x} {:08x} {:08x} {}",
                at.titleset,
                at.menu,
                a.left,
                a.top,
                a.right,
                a.bottom,
                palette.join(","),
                sub.normal.pci(),
                sub.highlight.pci(),
                sub.select.pci(),
                Digest::of_bytes(&sub.spu)
            ));
        }

        let run = StageRun::new(NATIVE_STAGE, NATIVE_STAGE_VERSION)
            .input(
                "program.json",
                Digest::of_bytes(program.to_json().as_bytes()),
            )
            .input("stills", Digest::of_bytes(stills.join("\n").as_bytes()))
            .input("overlays", Digest::of_bytes(overlays.join("\n").as_bytes()))
            .input("silence", file_digest(&silence.path)?);
        // The clips, only on a disc that plays them, so that a disc of stills keeps its
        // key.
        let mut clips = Vec::new();
        for (clip, files) in &media.clips {
            let sound = match &files.sound {
                Some(path) => file_digest(path)?.to_string(),
                None => "-".to_owned(),
            };
            clips.push(format!(
                "{} {} {sound}",
                clip.hash,
                file_digest(&files.video)?
            ));
        }
        let run = if clips.is_empty() {
            run
        } else {
            run.input("clips", Digest::of_bytes(clips.join("\n").as_bytes()))
        };
        // The sounds held under stills, likewise only on a disc that has any.
        let mut sounds = Vec::new();
        for (sound, path) in &media.sounds {
            sounds.push(format!("{} {}", sound.hash, file_digest(path)?));
        }
        let run = if sounds.is_empty() {
            run
        } else {
            run.input("sounds", Digest::of_bytes(sounds.join("\n").as_bytes()))
        };
        let key = run.key();
        if let Some(entry) = self.cache.lookup(&run)? {
            return Ok(VideoTs {
                dir: entry.files_dir().join(VIDEO_TS),
                key,
            });
        }

        let pending = self.cache.begin(&run)?;
        let dir = pending.files_dir().join(VIDEO_TS);
        fs::create_dir_all(&dir).at(&dir)?;
        let audio = fs::read(&silence.path).at(&silence.path)?;
        author_native(&dir, program, media, &audio)?;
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
