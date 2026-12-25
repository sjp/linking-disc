//! One AC-3 frame of silence, the audio of a menu.
//!
//! A menu needs no sound, but some players handle a VOB without an audio stream badly,
//! so every menu VOB carries one frame of silence in the format of every sound on the
//! disc ([`crate::sound`], decision 0004): 1536 samples at 48 kHz (32 ms), mono, at
//! 128 kbit/s, [`SILENCE_BYTES`] bytes. The pinned `ffmpeg` encodes it with
//! the arguments of [`silence_args`] (one thread, bitexact, ffmpeg's plain C code with
//! `-cpuflags 0`, as for every sound), so the bytes depend only on its version.
//!
//! Newer versions of ffmpeg write a second frame, which holds the last 256 samples of the
//! encoder's delay. It is silence as well, and only the first frame is kept.
//!
//! # Cache
//!
//! The frame is a run of the [`STAGE`] stage, keyed on the arguments and the ffmpeg
//! version; the entry holds one file, [`SILENCE_FILE`]. A disc needs it once, whatever
//! its menus.

use std::fs;
use std::path::PathBuf;
use std::process::Stdio;

use ld_cache::{Cache, Digest, ExternalTool, StageRun};

use crate::sound::AC3_SYNC;
use crate::{Error, Result};

/// The cache stage that encodes the silent frame.
pub const STAGE: &str = "silence";

/// Bumped whenever the frame changes for the same arguments for a reason the cache key
/// does not otherwise see.
const STAGE_VERSION: u32 = 1;

/// The name of the frame in its cache entry.
pub const SILENCE_FILE: &str = "silence.ac3";

/// The size of one AC-3 frame at 48 kHz and 128 kbit/s, in bytes.
pub const SILENCE_BYTES: usize = crate::AC3_FRAME_BYTES;

/// One AC-3 frame of silence in its cache entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedSilence {
    /// The frame in its cache entry.
    pub path: PathBuf,
    /// The cache key of the run that encoded it.
    pub key: Digest,
}

/// The ffmpeg arguments that encode the frame, before the output.
pub fn silence_args() -> Vec<String> {
    [
        "-cpuflags",
        "0",
        "-f",
        "lavfi",
        "-t",
        "0.032",
        "-i",
        "anullsrc=r=48000:cl=mono",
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
        "ac3",
    ]
    .map(str::to_owned)
    .to_vec()
}

/// The cache run that encodes the frame with `ffmpeg`.
pub fn silence_run(ffmpeg: &ExternalTool) -> StageRun {
    StageRun::new(STAGE, STAGE_VERSION)
        .setting("args", silence_args().join(" "))
        .external_tool(ffmpeg)
}

/// Encodes one AC-3 frame of silence with `ffmpeg` (the pinned `ffmpeg` tool), or
/// returns the one already in `cache`.
pub fn encode_silence(cache: &Cache, ffmpeg: &ExternalTool) -> Result<EncodedSilence> {
    let run = silence_run(ffmpeg);
    let key = run.key();
    if let Some(entry) = cache.lookup(&run)? {
        return Ok(EncodedSilence {
            path: entry.files_dir().join(SILENCE_FILE),
            key,
        });
    }
    let pending = cache.begin(&run)?;
    let path = pending.files_dir().join(SILENCE_FILE);
    let mut url = std::ffi::OsString::from("file:");
    url.push(path.as_os_str());
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-hide_banner", "-nostdin", "-y"])
        .args(silence_args())
        .arg(url)
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Spawn {
            tool: ffmpeg.name().to_owned(),
            path: path.clone(),
            source,
        })?;
    if !output.status.success() {
        return Err(Error::Failed {
            tool: ffmpeg.name().to_owned(),
            path,
            status: output.status.to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
    }
    let stream = fs::read(&path).map_err(|source| Error::Io {
        path: path.clone(),
        source,
    })?;
    let Some(frame) = first_frame(&stream) else {
        return Err(Error::NotOneAc3Frame {
            path,
            bytes: stream.len(),
        });
    };
    if frame.len() != stream.len() {
        fs::write(&path, frame).map_err(|source| Error::Io {
            path: path.clone(),
            source,
        })?;
    }
    let entry = pending.commit()?;
    Ok(EncodedSilence {
        path: entry.files_dir().join(SILENCE_FILE),
        key,
    })
}

/// The first frame of `stream`, if it is one or two whole AC-3 frames of
/// [`SILENCE_BYTES`].
fn first_frame(stream: &[u8]) -> Option<&[u8]> {
    let whole = matches!(stream.len() / SILENCE_BYTES, 1 | 2)
        && stream.len().is_multiple_of(SILENCE_BYTES)
        && stream
            .chunks(SILENCE_BYTES)
            .all(|frame| frame.starts_with(&AC3_SYNC));
    whole.then(|| &stream[..SILENCE_BYTES])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_is_encoded_by_plain_c_code() {
        let args = silence_args().join(" ");
        assert!(args.starts_with("-cpuflags 0 "), "{args}");
        assert!(args.contains("-c:a ac3 -b:a 128k -threads 1"), "{args}");
    }

    #[test]
    fn the_first_of_one_or_two_whole_frames_is_kept() {
        let frame = |fill: u8| {
            let mut frame = vec![fill; SILENCE_BYTES];
            frame[..AC3_SYNC.len()].copy_from_slice(&AC3_SYNC);
            frame
        };
        let (first, second) = (frame(1), frame(2));
        let both = [first.clone(), second.clone()].concat();
        assert_eq!(first_frame(&first), Some(&first[..]));
        assert_eq!(first_frame(&both), Some(&first[..]));

        assert_eq!(first_frame(&[]), None);
        assert_eq!(first_frame(&first[1..]), None);
        assert_eq!(first_frame(&both[..SILENCE_BYTES + 1]), None);
        assert_eq!(first_frame(&[&both[..], &second].concat()), None);
        assert_eq!(first_frame(&vec![0; SILENCE_BYTES]), None);
        let unsynced = [first, vec![0; SILENCE_BYTES]].concat();
        assert_eq!(first_frame(&unsynced), None);
    }
}
