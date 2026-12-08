//! Probes a tiny synthetic movie made at test time with ffmpeg. Skipped, with a message,
//! where ffmpeg or ffprobe is not installed.

use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use ld_cache::{Error as CacheError, ExternalTool, ToolPin};
use ld_media::{AudioInfo, FrameRate, Rational, StreamKind, VideoInfo, probe};

/// The pinned tool `name`, or `None` (with a message) if it is not installed. A
/// different version is used anyway, with a warning: the synthetic movie does not depend
/// on it.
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

/// Writes a QuickTime movie of five 64×48 `qtrle` frames at 10 fps with half a second
/// of mono 22.05 kHz PCM, and returns its path.
fn synthetic_movie(ffmpeg: &ExternalTool, name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ld-media-probe-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("synthetic movie.mov");
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-nostdin", "-y"])
        .args(["-f", "lavfi", "-i", "testsrc=size=64x48:rate=10"])
        .args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=22050"])
        .args([
            "-frames:v",
            "5",
            "-t",
            "0.5",
            "-c:v",
            "qtrle",
            "-c:a",
            "pcm_s16be",
        ])
        .args([
            "-threads",
            "1",
            "-flags",
            "+bitexact",
            "-fflags",
            "+bitexact",
        ])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "ffmpeg: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    path
}

#[test]
fn probes_codec_size_and_frame_count_of_a_synthetic_movie() {
    let (Some(ffmpeg), Some(ffprobe)) = (tool("ffmpeg"), tool("ffprobe")) else {
        return;
    };
    let path = synthetic_movie(&ffmpeg, "synthetic");
    let info = probe(&ffprobe, &path).unwrap();
    fs::remove_dir_all(path.parent().unwrap()).unwrap();

    assert_eq!(info.container, "mov,mp4,m4a,3gp,3g2,mj2");
    assert_eq!(info.duration, Some(Duration::from_millis(500)));
    assert_eq!(info.streams.len(), 2);

    let video = &info.streams[0];
    assert_eq!(video.index, 0);
    assert_eq!(video.codec.as_deref(), Some("qtrle"));
    assert_eq!(video.codec_tag.as_deref(), Some("rle "));
    assert_eq!(video.frame_count, Some(5));
    assert_eq!(video.duration, Some(Duration::from_millis(500)));
    assert_eq!(
        video.kind,
        StreamKind::Video(VideoInfo {
            width: Some(64),
            height: Some(48),
            pixel_format: Some("rgb24".into()),
            frame_rate: FrameRate::Constant(Rational { num: 10, den: 1 }),
        })
    );

    let audio = &info.streams[1];
    assert_eq!(audio.index, 1);
    assert_eq!(audio.codec.as_deref(), Some("pcm_s16be"));
    assert_eq!(audio.time_base, Some(Rational { num: 1, den: 22050 }));
    assert_eq!(
        audio.kind,
        StreamKind::Audio(AudioInfo {
            sample_rate: Some(22050),
            channels: Some(1),
            sample_format: Some("s16".into()),
        })
    );
}

#[test]
fn a_file_that_is_not_a_movie_is_an_error() {
    let Some(ffprobe) = tool("ffprobe") else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("ld-media-probe-bad-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("-not a movie.mov");
    fs::write(&path, b"not a movie").unwrap();
    let err = probe(&ffprobe, &path).unwrap_err();
    fs::remove_dir_all(&dir).unwrap();
    assert!(
        matches!(err, ld_media::Error::Failed { .. }),
        "unexpected error: {err}"
    );
}
