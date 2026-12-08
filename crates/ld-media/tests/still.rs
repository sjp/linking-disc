//! Encodes a synthetic still (colour bars with sharp, text-like edges) with the pinned
//! ffmpeg and checks the result with ffprobe. Skipped, with a message, where ffmpeg or
//! ffprobe is not installed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use image::{Rgb, RgbImage};
use ld_cache::fs::sorted_dir_entries;
use ld_cache::{Cache, Error as CacheError, ExternalTool, ToolPin};
use ld_ir::VideoStandard;
use ld_media::{STILL_FILE, VBV_BUFFER_BITS, encode_still};
use serde_json::Value;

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

/// A fresh, empty directory for one test.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ld-media-still-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A card-sized picture: eight vertical colour bars on the top two thirds, and below
/// them black "glyphs" (one-pixel strokes and dots) on white, as in a page of text.
fn test_card() -> RgbImage {
    const BARS: [[u8; 3]; 8] = [
        [255, 255, 255],
        [255, 255, 0],
        [0, 255, 255],
        [0, 255, 0],
        [255, 0, 255],
        [255, 0, 0],
        [0, 0, 255],
        [0, 0, 0],
    ];
    RgbImage::from_fn(544, 333, |x, y| {
        if y < 222 {
            Rgb(BARS[(x / 68) as usize])
        } else {
            let (cx, cy) = (x % 9, (y - 222) % 14);
            let stroke = cy < 10 && (cx == 1 || (cy == 0 || cy == 9) && cx < 6);
            let dot = cy == 4 && cx == 4 && (x / 9) % 3 == 0;
            if stroke || dot {
                Rgb([0, 0, 0])
            } else {
                Rgb([255, 255, 255])
            }
        }
    })
}

/// What ffprobe says about the stream and its frames.
fn ffprobe(ffprobe: &ExternalTool, path: &Path) -> Value {
    let mut input = std::ffi::OsString::from("file:");
    input.push(path.as_os_str());
    let output = ffprobe
        .command()
        .args([
            "-v",
            "error",
            "-hide_banner",
            "-of",
            "json",
            "-count_frames",
        ])
        .args(["-show_streams", "-show_frames", "-i"])
        .arg(input)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ffprobe: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_synthetic_still_encodes_to_identical_bytes_twice_for_each_standard() {
    let (Some(ffmpeg), Some(ffprobe_tool)) = (tool("ffmpeg"), tool("ffprobe")) else {
        return;
    };
    let dir = scratch("twice");
    let card = test_card();
    for standard in VideoStandard::ALL {
        // Two separate caches, so that both runs really encode.
        let first = encode_still(&Cache::new(dir.join("a")), &ffmpeg, &card, standard).unwrap();
        let second = encode_still(&Cache::new(dir.join("b")), &ffmpeg, &card, standard).unwrap();
        assert_eq!(first.key, second.key);
        assert_ne!(first.path, second.path);
        let bytes = fs::read(&first.path).unwrap();
        assert_eq!(bytes, fs::read(&second.path).unwrap(), "{standard}");
        assert_eq!(first.bytes, bytes.len() as u64);
        assert!(
            bytes.starts_with(&[0, 0, 1, 0xB3]),
            "a sequence header first"
        );
        assert!(
            bytes.ends_with(&[0, 0, 1, 0xB7]),
            "a sequence end code last"
        );
        assert!(first.bytes <= u64::from(VBV_BUFFER_BITS / 8));
        eprintln!("{standard}: {} bytes", first.bytes);

        // The entry holds the still alone; the raw frame is gone.
        let files: Vec<_> = sorted_dir_entries(first.path.parent().unwrap())
            .unwrap()
            .iter()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(files, [STILL_FILE]);

        // A second request is a cache hit for the same file.
        let again = encode_still(&Cache::new(dir.join("a")), &ffmpeg, &card, standard).unwrap();
        assert_eq!(again, first);

        check_stream(&ffprobe_tool, &first.path, standard);
    }
    fs::remove_dir_all(&dir).unwrap();
}

/// ffprobe confirms the size, the 4:3 aspect, the frame rate and a single I-frame.
fn check_stream(ffprobe_tool: &ExternalTool, path: &Path, standard: VideoStandard) {
    let info = ffprobe(ffprobe_tool, path);
    let streams = info["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 1);
    let stream = &streams[0];
    let size = standard.frame_size();
    assert_eq!(stream["codec_name"], "mpeg2video");
    assert_eq!(stream["width"], size.width);
    assert_eq!(stream["height"], size.height);
    assert_eq!(stream["display_aspect_ratio"], "4:3");
    assert_eq!(stream["pix_fmt"], "yuv420p");
    assert_eq!(stream["color_range"], "tv");
    assert_eq!(stream["field_order"], "tt");
    assert_eq!(stream["nb_read_frames"], "1");

    let frames = info["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 1);
    let frame = &frames[0];
    assert_eq!(frame["pict_type"], "I");
    // One frame lasts one frame period: duration (in time-base units) times the time
    // base times the frame rate is 1.
    let (tb_num, tb_den) = rational(stream["time_base"].as_str().unwrap());
    let duration = frame["duration"].as_u64().unwrap();
    let rate = standard.frame_rate();
    assert_eq!(
        duration * tb_num * u64::from(rate.num),
        tb_den * u64::from(rate.den),
        "{standard}: frame duration {duration} × {tb_num}/{tb_den} s"
    );
}

fn rational(s: &str) -> (u64, u64) {
    let (num, den) = s.split_once('/').unwrap();
    (num.parse().unwrap(), den.parse().unwrap())
}
