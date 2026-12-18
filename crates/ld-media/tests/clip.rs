//! Encodes synthetic movies, made at test time with the pinned ffmpeg, as clips and
//! checks the decoded result. Skipped, with a message, where ffmpeg or ffprobe is not
//! installed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use image::{Rgb, RgbImage};
use ld_cache::{Cache, Error as CacheError, ExternalTool, ToolPin};
use ld_ir::{SourceRect, SourceSize, VideoStandard};
use ld_media::{
    Backdrop, Clip, FrameGeometry, Held, LayerPart, LayeredClip, MOVIE_QUANTISER, MovieLayer, Span,
    decode_frames, encode_clip, encode_held, encode_layered, frame_plan, frame_times,
    movie_picture, picture_at, span_plan, still_frame,
};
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

fn tools() -> Option<(ExternalTool, ExternalTool)> {
    Some((tool("ffmpeg")?, tool("ffprobe")?))
}

const STANDARDS: [VideoStandard; 2] = [VideoStandard::Pal, VideoStandard::Ntsc];

/// The size of a card's picture.
const CARD: (u32, u32) = (544, 333);

/// Writes `pictures`, all of one size, as a lossless QuickTime movie (`qtrle`) at `fps`
/// frames per second, and returns its path.
fn movie(
    ffmpeg: &ExternalTool,
    dir: &Path,
    name: &str,
    fps: u32,
    pictures: &[RgbImage],
) -> PathBuf {
    let (width, height) = pictures[0].dimensions();
    let raw = dir.join(format!("{name}.rgb"));
    let bytes: Vec<u8> = pictures.iter().flat_map(|p| p.as_raw().clone()).collect();
    fs::write(&raw, bytes).unwrap();
    let path = dir.join(format!("{name}.mov"));
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-nostdin", "-y"])
        .args(["-f", "rawvideo", "-pixel_format", "rgb24"])
        .arg("-video_size")
        .arg(format!("{width}x{height}"))
        .arg("-framerate")
        .arg(fps.to_string())
        .arg("-i")
        .arg(&raw)
        .args(["-c:v", "qtrle", "-threads", "1", "-flags", "+bitexact"])
        .args(["-fflags", "+bitexact"])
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

/// The frames of an encoded clip, decoded.
fn decoded(ffmpeg: &ExternalTool, path: &Path, standard: VideoStandard) -> Vec<RgbImage> {
    let size = standard.frame_size();
    let mut frames = Vec::new();
    decode_frames(ffmpeg, path, size.width, size.height, |f| frames.push(f)).unwrap();
    frames
}

#[test]
fn two_runs_give_the_same_bytes() {
    let Some((ffmpeg, ffprobe)) = tools() else {
        return;
    };
    let dir = ScratchDir::new("ld-media-clip-twice");
    // A moving gradient, so that the GOPs have something to predict.
    let pictures: Vec<RgbImage> = (0..8)
        .map(|n| {
            RgbImage::from_fn(96, 64, |x, y| {
                Rgb([(x * 2 + n * 9) as u8, (y * 3) as u8, (x + y + n * 20) as u8])
            })
        })
        .collect();
    let path = movie(&ffmpeg, dir.path(), "gradient", 15, &pictures);
    let look = RgbImage::from_fn(CARD.0, CARD.1, |x, y| {
        Rgb([(x / 3) as u8, (y / 2) as u8, 90])
    });
    for standard in STANDARDS {
        for backdrop in [
            Backdrop::Card {
                look: &look,
                left: 301,
                top: 17,
            },
            Backdrop::FullScreen,
        ] {
            let clip = Clip {
                movie: &path,
                backdrop,
                standard,
                quantiser: MOVIE_QUANTISER,
                span: Span::WHOLE,
            };
            let a = encode_clip(&Cache::new(dir.join("a")), &ffmpeg, &ffprobe, &clip).unwrap();
            let b = encode_clip(&Cache::new(dir.join("b")), &ffmpeg, &ffprobe, &clip).unwrap();
            assert_eq!(a.key, b.key);
            assert_eq!(fs::read(&a.path).unwrap(), fs::read(&b.path).unwrap());
            assert!(fs::read(&a.path).unwrap().ends_with(&[0, 0, 1, 0xB7]));
            // The second run on the same cache is a hit.
            let again = encode_clip(&Cache::new(dir.join("a")), &ffmpeg, &ffprobe, &clip).unwrap();
            assert_eq!(again, a);
        }
    }
}

/// Dark or light: the look and the movie of the position test.
const DARK: u8 = 40;
const LIGHT: u8 = 200;

#[test]
fn a_movie_lands_at_its_mapped_place_to_the_pixel() {
    let Some((ffmpeg, ffprobe)) = tools() else {
        return;
    };
    let dir = ScratchDir::new("ld-media-clip-place");
    let pictures = vec![RgbImage::from_pixel(67, 45, Rgb([LIGHT; 3])); 3];
    let path = movie(&ffmpeg, dir.path(), "flat", 10, &pictures);
    let look = RgbImage::from_pixel(CARD.0, CARD.1, Rgb([DARK; 3]));
    // One place inside the card, one partly off its top left corner.
    for (left, top) in [(101, 77), (-20, -9)] {
        for standard in STANDARDS {
            let clip = Clip {
                movie: &path,
                backdrop: Backdrop::Card {
                    look: &look,
                    left,
                    top,
                },
                standard,
                quantiser: MOVIE_QUANTISER,
                span: Span::WHOLE,
            };
            let encoded =
                encode_clip(&Cache::new(dir.join("cache")), &ffmpeg, &ffprobe, &clip).unwrap();
            let geometry = FrameGeometry::new(
                SourceSize {
                    width: CARD.0,
                    height: CARD.1,
                },
                standard,
            )
            .unwrap();
            let picture = geometry.picture();
            // The movie's exact edges in output pixels, clipped to the card.
            let (sw, sh) = (f64::from(CARD.0), f64::from(CARD.1));
            let x = |v: i32| {
                f64::from(picture.left)
                    + f64::from(v.clamp(0, CARD.0 as i32)) * f64::from(picture.width()) / sw
            };
            let y = |v: i32| {
                f64::from(picture.top)
                    + f64::from(v.clamp(0, CARD.1 as i32)) * f64::from(picture.height()) / sh
            };
            let (l, r) = (x(left), x(left + 67));
            let (t, b) = (y(top), y(top + 45));
            // It lies within the rectangle the buttons' mapping gives.
            let mapped = geometry
                .map_rect(SourceRect {
                    left,
                    top,
                    right: left + 67,
                    bottom: top + 45,
                })
                .unwrap();
            assert!(f64::from(mapped.left) <= l && r <= f64::from(mapped.right));
            assert!(f64::from(mapped.top) <= t && b <= f64::from(mapped.bottom));

            let frames = decoded(&ffmpeg, &encoded.path, standard);
            let length = if standard == VideoStandard::Pal { 8 } else { 9 };
            assert_eq!(frames.len(), length, "{standard}: 0.3 s");
            for frame in &frames {
                for (c, row, pixel) in frame.enumerate_pixels() {
                    let (cx, cy) = (f64::from(c) + 0.5, f64::from(row) + 0.5);
                    let inside = cx > l + 0.5 && cx < r - 0.5 && cy > t + 0.5 && cy < b - 0.5;
                    let outside = cx < l - 0.5 || cx > r + 0.5 || cy < t - 0.5 || cy > b + 0.5;
                    let on_card = picture.left <= c
                        && c < picture.right
                        && picture.top <= row
                        && row < picture.bottom;
                    let light = pixel.0[1] > (DARK + LIGHT) / 2;
                    let at = || format!("{standard} at {left},{top}: pixel {c},{row} {pixel:?}");
                    if inside {
                        assert!(light, "{}", at());
                    } else if outside {
                        assert!(!light, "{}", at());
                        if !on_card {
                            assert!(pixel.0[1] < 24, "bars are black: {}", at());
                        }
                    }
                }
            }
        }
    }
}

/// A movie whose picture `n` is grey at `step × (n + 1)`.
fn numbered(count: u32, step: u32) -> Vec<RgbImage> {
    (0..count)
        .map(|n| RgbImage::from_pixel(32, 32, Rgb([(step * (n + 1)) as u8; 3])))
        .collect()
}

#[test]
fn frame_rates_change_only_by_repeating_and_dropping_pictures() {
    let Some((ffmpeg, ffprobe)) = tools() else {
        return;
    };
    let dir = ScratchDir::new("ld-media-clip-rate");
    let look = RgbImage::new(CARD.0, CARD.1);
    for (fps, count, step) in [(12, 12, 20), (30, 30, 8)] {
        let path = movie(
            &ffmpeg,
            dir.path(),
            &format!("numbered{fps}"),
            fps,
            &numbered(count, step),
        );
        let times = frame_times(&ffprobe, &path).unwrap();
        assert_eq!(times.timestamps.len(), count as usize);
        for standard in STANDARDS {
            let clip = Clip {
                movie: &path,
                backdrop: Backdrop::Card {
                    look: &look,
                    left: 200,
                    top: 150,
                },
                standard,
                quantiser: MOVIE_QUANTISER,
                span: Span::WHOLE,
            };
            let encoded =
                encode_clip(&Cache::new(dir.join("cache")), &ffmpeg, &ffprobe, &clip).unwrap();
            let geometry = FrameGeometry::new(
                SourceSize {
                    width: CARD.0,
                    height: CARD.1,
                },
                standard,
            )
            .unwrap();
            let place = geometry
                .map_rect(SourceRect {
                    left: 200,
                    top: 150,
                    right: 232,
                    bottom: 182,
                })
                .unwrap();
            let (cx, cy) = (
                (place.left + place.right) / 2,
                (place.top + place.bottom) / 2,
            );
            let shown: Vec<u32> = decoded(&ffmpeg, &encoded.path, standard)
                .iter()
                .map(|frame| {
                    let grey = u32::from(frame.get_pixel(cx, cy).0[1]);
                    (grey + step / 2) / step - 1
                })
                .collect();
            let plan = frame_plan(&times, standard.frame_rate());
            let expected: Vec<u32> = plan
                .iter()
                .enumerate()
                .flat_map(|(n, &times)| std::iter::repeat_n(n as u32, times as usize))
                .collect();
            assert_eq!(shown, expected, "{fps} fps in {standard}");
            // A second's pictures fill a second of frames.
            let frames = if standard == VideoStandard::Pal {
                25
            } else {
                30
            };
            assert_eq!(shown.len(), frames);
            assert_eq!(shown[0], 0);
            assert_eq!(*shown.last().unwrap(), count - 1);
            for pair in shown.windows(2) {
                let step = pair[1] - pair[0];
                if fps < 25 {
                    assert!(step <= 1, "only repeats: {shown:?}");
                } else {
                    assert!(
                        (1..=2).contains(&step) || fps == 30 && step == 1,
                        "{shown:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_held_picture_lasts_its_frames_and_shows_as_a_still() {
    let Some((ffmpeg, _)) = tools() else {
        return;
    };
    let dir = ScratchDir::new("ld-media-clip-held");
    let picture = RgbImage::from_fn(CARD.0, CARD.1, |x, y| {
        Rgb([(x / 3) as u8, (y / 2) as u8, 90])
    });
    for standard in STANDARDS {
        let held = Held {
            picture: &picture,
            frames: 20,
            standard,
            quantiser: MOVIE_QUANTISER,
        };
        let a = encode_held(&Cache::new(dir.join("a")), &ffmpeg, &held).unwrap();
        let b = encode_held(&Cache::new(dir.join("b")), &ffmpeg, &held).unwrap();
        assert_eq!(a.key, b.key);
        assert_eq!(fs::read(&a.path).unwrap(), fs::read(&b.path).unwrap());
        assert!(fs::read(&a.path).unwrap().ends_with(&[0, 0, 1, 0xB7]));
        assert_eq!(
            encode_held(&Cache::new(dir.join("a")), &ffmpeg, &held).unwrap(),
            a
        );
        let frames = decoded(&ffmpeg, &a.path, standard);
        assert_eq!(frames.len(), 20);
        // Every frame is the picture made a still, within the coding's error.
        let still = still_frame(&picture, standard).unwrap();
        for frame in &frames {
            let diff: u64 = frame
                .as_raw()
                .iter()
                .zip(still.as_raw())
                .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                .sum();
            assert!(
                diff / (frame.as_raw().len() as u64) < 4,
                "mean error {diff}"
            );
        }
    }
}

#[test]
fn a_span_plays_its_part_of_the_movie_forwards_or_backwards() {
    let Some((ffmpeg, ffprobe)) = tools() else {
        return;
    };
    let dir = ScratchDir::new("ld-media-clip-span");
    let look = RgbImage::new(CARD.0, CARD.1);
    let step = 20;
    let path = movie(&ffmpeg, dir.path(), "numbered", 10, &numbered(10, step));
    let times = frame_times(&ffprobe, &path).unwrap();
    for standard in STANDARDS {
        let geometry = FrameGeometry::new(
            SourceSize {
                width: CARD.0,
                height: CARD.1,
            },
            standard,
        )
        .unwrap();
        let place = geometry
            .map_rect(SourceRect {
                left: 200,
                top: 150,
                right: 232,
                bottom: 182,
            })
            .unwrap();
        let (cx, cy) = (
            (place.left + place.right) / 2,
            (place.top + place.bottom) / 2,
        );
        // The second half of the movie, backwards: pictures 9 to 5.
        let span = Span {
            from_millis: 500,
            to_millis: None,
            backwards: true,
        };
        let clip = Clip {
            movie: &path,
            backdrop: Backdrop::Card {
                look: &look,
                left: 200,
                top: 150,
            },
            standard,
            quantiser: MOVIE_QUANTISER,
            span,
        };
        let encoded =
            encode_clip(&Cache::new(dir.join("cache")), &ffmpeg, &ffprobe, &clip).unwrap();
        let shown: Vec<u32> = decoded(&ffmpeg, &encoded.path, standard)
            .iter()
            .map(|frame| {
                let grey = u32::from(frame.get_pixel(cx, cy).0[1]);
                (grey + step / 2) / step - 1
            })
            .collect();
        let plan = ld_media::span_plan(&times, standard.frame_rate(), span);
        let expected: Vec<u32> = plan
            .iter()
            .enumerate()
            .rev()
            .flat_map(|(n, &times)| std::iter::repeat_n(n as u32, times as usize))
            .collect();
        assert_eq!(shown, expected, "{standard}");
        assert_eq!(shown.first(), Some(&9));
        assert_eq!(shown.last(), Some(&5));
        // Another span of the same movie is another clip.
        let whole = Clip {
            span: Span::WHOLE,
            ..clip
        };
        let other = encode_clip(&Cache::new(dir.join("cache")), &ffmpeg, &ffprobe, &whole).unwrap();
        assert_ne!(other.key, encoded.key);
    }
}

/// The centre, in the frame of `standard`, of a 32-pixel square at `left`, `top` on a
/// card.
fn centre(standard: VideoStandard, left: i32, top: i32) -> (u32, u32) {
    let geometry = FrameGeometry::new(
        SourceSize {
            width: CARD.0,
            height: CARD.1,
        },
        standard,
    )
    .unwrap();
    let place = geometry
        .map_rect(SourceRect {
            left,
            top,
            right: left + 32,
            bottom: top + 32,
        })
        .unwrap();
    (
        (place.left + place.right) / 2,
        (place.top + place.bottom) / 2,
    )
}

#[test]
fn layers_play_their_parts_together_and_hold_their_pictures_between_them() {
    let Some((ffmpeg, ffprobe)) = tools() else {
        return;
    };
    let dir = ScratchDir::new("ld-media-clip-layered");
    let look = RgbImage::new(CARD.0, CARD.1);
    let step = 20;
    let path = movie(&ffmpeg, dir.path(), "numbered", 10, &numbered(10, step));
    let times = frame_times(&ffprobe, &path).unwrap();
    // The first layer plays the movie's first half at once; the second holds the
    // movie's third picture, then from half a second plays its second half backwards,
    // and then its first two pictures.
    let first = [LayerPart {
        start_millis: 0,
        span: Span {
            from_millis: 0,
            to_millis: Some(500),
            backwards: false,
        },
    }];
    let second = [
        LayerPart {
            start_millis: 0,
            span: Span {
                from_millis: 200,
                to_millis: Some(200),
                backwards: false,
            },
        },
        LayerPart {
            start_millis: 500,
            span: Span {
                from_millis: 500,
                to_millis: None,
                backwards: true,
            },
        },
        LayerPart {
            start_millis: 1000,
            span: Span {
                from_millis: 0,
                to_millis: Some(200),
                backwards: false,
            },
        },
    ];
    let layers = [
        MovieLayer {
            movie: &path,
            left: 100,
            top: 100,
            parts: &first,
        },
        MovieLayer {
            movie: &path,
            left: 300,
            top: 150,
            parts: &second,
        },
    ];
    for standard in STANDARDS {
        let clip = LayeredClip {
            look: &look,
            layers: &layers,
            standard,
            quantiser: MOVIE_QUANTISER,
        };
        let a = encode_layered(&Cache::new(dir.join("a")), &ffmpeg, &ffprobe, &clip).unwrap();
        let b = encode_layered(&Cache::new(dir.join("b")), &ffmpeg, &ffprobe, &clip).unwrap();
        assert_eq!(a.key, b.key);
        assert_eq!(fs::read(&a.path).unwrap(), fs::read(&b.path).unwrap());
        assert!(fs::read(&a.path).unwrap().ends_with(&[0, 0, 1, 0xB7]));
        let frames = decoded(&ffmpeg, &a.path, standard);
        let shown = |left, top| -> Vec<u32> {
            let (cx, cy) = centre(standard, left, top);
            frames
                .iter()
                .map(|frame| (u32::from(frame.get_pixel(cx, cy).0[1]) + step / 2) / step - 1)
                .collect()
        };
        let rate = standard.frame_rate();
        let plays = |span: Span| -> Vec<u32> {
            let plan = span_plan(&times, rate, span);
            let mut out: Vec<u32> = plan
                .iter()
                .enumerate()
                .flat_map(|(n, &times)| std::iter::repeat_n(n as u32, times as usize))
                .collect();
            if span.backwards {
                out.reverse();
            }
            out
        };
        // The frame a time in milliseconds starts on, rounded to the nearest.
        let frame = |millis: u64| -> usize {
            let num = millis * u64::from(rate.num);
            let den = 1000 * u64::from(rate.den);
            ((2 * num + den) / (2 * den)) as usize
        };
        // The first layer: its half, then the picture where it stopped.
        let mut expected = plays(first[0].span);
        expected.resize(frames.len(), 5);
        assert_eq!(shown(100, 100), expected, "{standard}");
        // The second: the third picture held until its second part, the second half
        // backwards and then the picture it started from, until its last part.
        let mut expected = vec![2; frame(500)];
        expected.extend(plays(second[1].span));
        expected.resize(frame(1000), 5);
        expected.extend(plays(second[2].span));
        assert_eq!(shown(300, 150), expected, "{standard}");
        assert_eq!(frames.len(), expected.len());
    }
    // The picture a still draws at a time.
    assert_eq!(picture_at(&times, 0), Some(0));
    assert_eq!(picture_at(&times, 199), Some(1));
    assert_eq!(picture_at(&times, 200), Some(2));
    assert_eq!(picture_at(&times, 5000), Some(9));
    let picture = movie_picture(&ffmpeg, &ffprobe, &path, 250).unwrap();
    assert_eq!(picture.get_pixel(16, 16).0[1], (3 * step) as u8);
}
