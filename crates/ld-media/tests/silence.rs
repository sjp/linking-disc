//! Encodes the silent AC-3 frame of the menus with the pinned ffmpeg and decodes it
//! again. Skipped, with a message, where ffmpeg is not installed.

use std::fs;
use std::process::Stdio;

use ld_cache::{Cache, Error as CacheError, ExternalTool, ToolPin};
use ld_media::{SILENCE_BYTES, encode_silence};
use ld_testkit::ScratchDir;

/// The pinned tool `name`, or `None` (with a message) if it is not installed. A
/// different version is used anyway, with a warning: the checks do not depend on it.
fn tool(name: &str) -> Option<ExternalTool> {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tools up like the CLI does; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    match ExternalTool::find(ToolPin::pinned(name).unwrap(), &search_path) {
        Ok(tool) => {
            if !tool.matches() {
                eprintln!(
                    "warning: {name} is not the pinned version: {}",
                    tool.version()
                );
            }
            Some(tool)
        }
        Err(CacheError::ToolNotFound { .. }) => {
            eprintln!("skipped: {name} is not installed");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn the_silent_frame_is_one_ac3_frame_of_zero_samples_and_encodes_the_same_twice() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let dir = ScratchDir::new("ld-media-silence");
    let first = encode_silence(&Cache::new(dir.join("a")), &ffmpeg).unwrap();
    let second = encode_silence(&Cache::new(dir.join("b")), &ffmpeg).unwrap();
    let cached = encode_silence(&Cache::new(dir.join("a")), &ffmpeg).unwrap();
    assert_eq!(first, cached, "the second run is a cache hit");
    assert_eq!(first.key, second.key);
    let frame = fs::read(&first.path).unwrap();
    assert_eq!(frame, fs::read(&second.path).unwrap());
    assert_eq!(frame.len(), SILENCE_BYTES);

    // Decoded: 1536 stereo samples, silent but for the decoder's dither (the frame asks
    // for it), which reaches the least significant bit at most.
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-nostdin", "-f", "ac3", "-i"])
        .arg(&first.path)
        .args(["-f", "s16le", "-ac", "2", "-"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout.len(), 1536 * 2 * 2);
    let loudest = output
        .stdout
        .chunks(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs())
        .max();
    assert!(loudest <= Some(1), "{loudest:?}");
}
