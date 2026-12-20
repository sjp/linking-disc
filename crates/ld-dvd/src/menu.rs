//! Menu VOBs: a menu's still and highlight overlay muxed into one MPEG program stream.
//!
//! Each menu goes through two tools:
//!
//! 1. The pinned `ffmpeg` muxes the encoded still (an MPEG-2 elementary stream holding
//!    one I-frame) into a DVD program stream ([`mux_args`]), copying the video as it is
//!    and adding one AC-3 frame of silence, encoded with ffmpeg's plain C code
//!    (`-cpuflags 0`) as every sound is, so that it is the same on every CPU. A menu needs no sound, but some players
//!    handle a VOB without an audio stream badly, and one silent frame costs a few
//!    hundred bytes. The `dvd` muxer leaves room for the navigation packs that dvdauthor
//!    fills in.
//! 2. The pinned `spumux` adds the overlay ([`Overlay`]) as subpicture stream 0: its
//!    three PNGs and its control file, which names the buttons by number with their
//!    rectangles and neighbours. It runs in the directory of the PNGs, reading the muxed
//!    still on standard input and writing the menu on standard output.
//!
//! # Cache
//!
//! Each menu is a run of the [`STAGE`] stage, keyed on the content of the still, the
//! PNGs and the control file, the ffmpeg and spumux arguments and the tool versions.
//! The commands of the buttons are not part of it: dvdauthor adds them later, so a
//! change of target does not rebuild the menu. The entry keeps every intermediate:
//! [`STILL_VOB`], the PNGs, [`SPUMUX_XML`] and the result, [`MENU_VOB`].

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use ld_cache::{Cache, Digest, ExternalTool, StageRun};
use ld_media::{Overlay, OverlayFiles, OverlayPngs};

use crate::error::{Error, IoContext, Result};

/// The cache stage that builds menu VOBs.
pub const STAGE: &str = "dvd-menu";

/// Bumped whenever the menu VOB changes for the same inputs and settings for a reason
/// the cache key does not otherwise see.
const STAGE_VERSION: u32 = 2;

/// The still muxed into a program stream, without the overlay.
pub const STILL_VOB: &str = "still.mpg";

/// The menu: the still with its overlay.
pub const MENU_VOB: &str = "menu.mpg";

/// The spumux control file.
pub const SPUMUX_XML: &str = "spumux.xml";

/// The names of the overlay images.
pub const OVERLAY_FILES: OverlayFiles<'static> = OverlayFiles {
    image: "image.png",
    highlight: "highlight.png",
    select: "select.png",
};

/// The still taken from the still stage; ffmpeg reads it as an MPEG-2 video stream.
const STILL_FORMAT: &str = "mpegvideo";

/// The ffmpeg arguments after the still's input: the silent audio input and the
/// output settings.
pub fn mux_args() -> Vec<String> {
    [
        // ffmpeg's own code for every CPU, so the silence is the same on every machine.
        "-cpuflags",
        "0",
        // One AC-3 frame (1536 samples at 48 kHz) of mono silence, as
        // `ld_media::encode_silence` makes it.
        "-f",
        "lavfi",
        "-t",
        "0.032",
        "-i",
        "anullsrc=r=48000:cl=mono",
        "-map",
        "0:v",
        "-map",
        "1:a",
        "-c:v",
        "copy",
        "-c:a",
        "ac3",
        "-b:a",
        "128k",
        "-threads",
        "1",
        "-flags",
        "+bitexact",
        "-fflags",
        "+bitexact",
        "-f",
        "dvd",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// The spumux arguments before the control file: DVD mode, subpicture stream 0.
pub const SPUMUX_ARGS: [&str; 4] = ["-m", "dvd", "-s", "0"];

/// A menu VOB in its cache entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuVob {
    /// The still muxed into a program stream, without the overlay.
    pub still: PathBuf,
    /// The menu: the still with its overlay.
    pub menu: PathBuf,
    /// The cache key of the run that built it.
    pub key: Digest,
}

/// The cache run that builds the menu of `still` (the content hash of the encoded
/// still) with `overlay`, drawn as `pngs`.
pub fn menu_run(
    still: Digest,
    overlay: &Overlay,
    pngs: &OverlayPngs,
    ffmpeg: &ExternalTool,
    spumux: &ExternalTool,
) -> StageRun {
    StageRun::new(STAGE, STAGE_VERSION)
        .input("still", still)
        .input(OVERLAY_FILES.image, Digest::of_bytes(&pngs.image))
        .input(OVERLAY_FILES.highlight, Digest::of_bytes(&pngs.highlight))
        .input(OVERLAY_FILES.select, Digest::of_bytes(&pngs.select))
        .input(
            SPUMUX_XML,
            Digest::of_bytes(overlay.spumux_xml(OVERLAY_FILES).as_bytes()),
        )
        .setting("video_standard", overlay.standard().name())
        .setting("mux_args", mux_args().join(" "))
        .setting("spumux_args", SPUMUX_ARGS.join(" "))
        .external_tool(ffmpeg)
        .external_tool(spumux)
}

/// Builds the menu VOB of the encoded still at `still` with `overlay`, or returns the
/// one already in `cache`.
pub fn menu_vob(
    cache: &Cache,
    ffmpeg: &ExternalTool,
    spumux: &ExternalTool,
    still: &Path,
    overlay: &Overlay,
) -> Result<MenuVob> {
    let pngs = overlay.render();
    let run = menu_run(file_digest(still)?, overlay, &pngs, ffmpeg, spumux);
    let key = run.key();
    let found = |dir: PathBuf| MenuVob {
        still: dir.join(STILL_VOB),
        menu: dir.join(MENU_VOB),
        key,
    };
    if let Some(entry) = cache.lookup(&run)? {
        return Ok(found(entry.files_dir()));
    }

    let pending = cache.begin(&run)?;
    let dir = pending.files_dir();
    for (name, bytes) in [
        (OVERLAY_FILES.image, &pngs.image),
        (OVERLAY_FILES.highlight, &pngs.highlight),
        (OVERLAY_FILES.select, &pngs.select),
        (SPUMUX_XML, &overlay.spumux_xml(OVERLAY_FILES).into_bytes()),
    ] {
        let path = dir.join(name);
        fs::write(&path, bytes).at(path)?;
    }

    let still_vob = dir.join(STILL_VOB);
    let output = ffmpeg
        .command()
        .current_dir(&dir)
        .args(["-v", "error", "-hide_banner", "-nostdin", "-y"])
        .args(["-fflags", "+genpts", "-f", STILL_FORMAT, "-i"])
        .arg(file_url(still))
        .args(mux_args())
        .arg(file_url(&still_vob))
        .stdin(Stdio::null())
        .output();
    check(ffmpeg, &dir, output)?;

    let menu_vob = dir.join(MENU_VOB);
    let input = File::open(&still_vob).at(&still_vob)?;
    let out = File::create(&menu_vob).at(&menu_vob)?;
    let output = spumux
        .command()
        .current_dir(&dir)
        .args(SPUMUX_ARGS)
        .arg(SPUMUX_XML)
        .stdin(input)
        .stdout(out)
        .stderr(Stdio::piped())
        .output();
    check(spumux, &dir, output)?;

    let entry = pending.commit()?;
    Ok(found(entry.files_dir()))
}

/// The content hash of the file at `path`.
pub(crate) fn file_digest(path: &Path) -> Result<Digest> {
    let file = File::open(path).at(path)?;
    Ok(Digest::of_reader(file).at(path)?.0)
}

/// `file:` followed by `path`, so that ffmpeg does not take a path that looks like a
/// URL or an option for one.
fn file_url(path: &Path) -> std::ffi::OsString {
    let mut url = std::ffi::OsString::from("file:");
    url.push(path.as_os_str());
    url
}

/// The most of a failed tool's standard error kept in an error.
const STDERR_TAIL: usize = 4000;

/// Fails unless `output`, from running `tool` in `dir`, is a successful exit.
pub(crate) fn check(
    tool: &ExternalTool,
    dir: &Path,
    output: std::io::Result<Output>,
) -> Result<()> {
    let output = output.map_err(|source| Error::Spawn {
        tool: tool.name().to_owned(),
        dir: dir.to_owned(),
        source,
    })?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr = stderr.trim();
    let start = stderr
        .char_indices()
        .map(|(i, _)| i)
        .find(|&i| stderr.len() - i <= STDERR_TAIL)
        .unwrap_or(stderr.len());
    Err(Error::Failed {
        tool: tool.name().to_owned(),
        dir: dir.to_owned(),
        status: output.status.to_string(),
        stderr: stderr[start..].to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_silence_is_encoded_by_plain_c_code_and_the_still_copied() {
        let args = mux_args().join(" ");
        assert!(args.starts_with("-cpuflags 0 "), "{args}");
        assert!(args.contains("-c:v copy -c:a ac3 -b:a 128k"), "{args}");
    }
}
