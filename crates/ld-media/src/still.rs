//! Card stills as single MPEG-2 I-frames.
//!
//! Each still goes through the same steps:
//!
//! 1. **Scale** the decoded RGB picture to the picture rectangle of its
//!    [`FrameGeometry`] with [`SCALE_FILTER`], on both axes at once, so odd source
//!    heights (333, 334 lines) are absorbed by the scale and nothing is cropped.
//! 2. **Pad** it to the full frame with black bars.
//! 3. **Convert** to BT.601 limited-range Y'CbCr 4:2:0 ([`Yuv420`]) in our own code.
//! 4. **Encode** the raw frame with the pinned `ffmpeg` (`mpeg2video`) into an MPEG-2
//!    elementary stream holding one I-frame, with the settings of [`encoder_args`].
//!
//! Steps 1 to 3 are done in Rust so that they are exact and the same on every machine;
//! ffmpeg only encodes.
//!
//! # Scaling filter
//!
//! [`SCALE_FILTER`] is Catmull-Rom (the cubic with B = 0, C = ½), as implemented by
//! `image::imageops::resize`. Its kernel is a polynomial, so the resampler does only
//! additions, multiplications and divisions in `f32`, which IEEE 754 rounds the same way
//! everywhere. Lanczos would be a little sharper, but its kernel calls `sin`, whose
//! result comes from the platform's maths library and may differ between machines.
//!
//! # Encoder settings
//!
//! - One frame, every frame an I-frame, at a fixed quantiser ([`QUANTISER`]) instead of
//!   a target bitrate: the size follows the picture's detail, and no rate control state
//!   can make two runs differ.
//! - `-threads 1` and `bitexact` flags, so the bytes depend only on the input and the
//!   ffmpeg version.
//! - The integer forward DCT and the simple inverse DCT (`-dct int -idct simple`), in
//!   ffmpeg's plain C. Left to choose, ffmpeg takes a forward DCT written for the CPU
//!   (SSE2 on x86-64, NEON on arm64) and, on arm64, a NEON inverse DCT, none of which
//!   gives the C code's results, so the stream would differ between architectures.
//!   With these two named, the bytes are the same on both. They cost about 6 % in
//!   encoding time; the picture and its size are within ±0.03 dB PSNR and ±0.7 % of the
//!   CPU's own DCTs.
//! - Interlaced coding (`+ildct`, top field first): DVD-Video requires
//!   `progressive_sequence = 0`, which ffmpeg writes only for interlaced coding. A still
//!   loses nothing by it; the encoder still chooses frame DCT where it is better.
//! - The sequence header carries the frame size and rate of the [`VideoStandard`], the
//!   4:3 display aspect, the DVD maximum bitrate and VBV buffer size
//!   ([`VBV_BUFFER_BITS`]), and the BT.601 colour description of the standard.
//!
//! ffmpeg ends the stream after the picture without a `sequence_end_code`, which the
//! MPEG-2 syntax requires at the end of every video sequence and which tells a decoder
//! that no further picture follows. It is appended here.
//!
//! An encoded still larger than the VBV buffer could not be decoded by a player that
//! follows the buffer model, so it is an error ([`Error::StillTooLarge`]).
//!
//! # Cache
//!
//! Each still is a run of the [`STAGE`] stage, keyed on the hash of its pixels, the
//! standard, the filter and conversion names, the encoder arguments and the ffmpeg
//! version. The entry holds one file, [`STILL_FILE`]; the manifest records its size.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use image::RgbImage;
use image::imageops::{self, FilterType};
use ld_cache::{Cache, Digest, ExternalTool, StageRun};
use ld_ir::{SourceSize, VideoStandard};

use crate::{EmptySource, Error, FrameGeometry, Result, Yuv420};

/// The cache stage that encodes stills.
pub const STAGE: &str = "still";

/// Bumped whenever the encoded bytes change for the same pixels, standard and settings
/// for a reason the cache key does not otherwise see.
const STAGE_VERSION: u32 = 1;

/// The name of the encoded still in its cache entry.
pub const STILL_FILE: &str = "still.m2v";

/// The raw frame handed to ffmpeg; removed before the entry is committed.
const RAW_FILE: &str = "still.yuv";

/// The filter that scales stills to the output picture.
pub const SCALE_FILTER: FilterType = FilterType::CatmullRom;

/// [`SCALE_FILTER`]'s name in cache keys.
pub(crate) const SCALE_FILTER_NAME: &str = "catmull-rom";

/// The colour conversion's name in cache keys: see [`Yuv420`].
pub(crate) const CONVERSION_NAME: &str = "bt601-limited-420-box";

/// The MPEG-2 quantiser scale (`-q:v`) every still is encoded at: 1 is the finest, 31
/// the coarsest. 2 keeps card stills free of visible artefacts at about 50–70 KB each.
pub const QUANTISER: u32 = 2;

/// The VBV buffer size of DVD-Video MPEG-2, in bits (112 × 16 kbit).
pub const VBV_BUFFER_BITS: u32 = 1_835_008;

/// A still encoded as an MPEG-2 elementary stream holding one I-frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncodedStill {
    /// The encoded still in its cache entry.
    pub path: PathBuf,
    /// Its size in bytes.
    pub bytes: u64,
    /// The cache key of the run that encoded it.
    pub key: Digest,
}

/// The still as a full output frame of `standard`: scaled into the picture rectangle of
/// its [`FrameGeometry`] with [`SCALE_FILTER`], with black bars around it.
pub fn still_frame(image: &RgbImage, standard: VideoStandard) -> Result<RgbImage, EmptySource> {
    let (width, height) = image.dimensions();
    let geometry = FrameGeometry::new(SourceSize { width, height }, standard)?;
    let picture = geometry.picture();
    let scaled = imageops::resize(image, picture.width(), picture.height(), SCALE_FILTER);
    let frame_size = geometry.frame();
    let mut frame = RgbImage::new(frame_size.width, frame_size.height);
    imageops::replace(
        &mut frame,
        &scaled,
        i64::from(picture.left),
        i64::from(picture.top),
    );
    Ok(frame)
}

/// The ffmpeg arguments that encode the raw frame (after the input) for `standard`.
pub fn encoder_args(standard: VideoStandard) -> Vec<String> {
    let (video_format, colour) = match standard {
        VideoStandard::Pal => ("pal", ["bt470bg", "gamma28", "bt470bg"]),
        VideoStandard::Ntsc => ("ntsc", ["smpte170m", "smpte170m", "smpte170m"]),
    };
    let [primaries, transfer, matrix] = colour;
    let args = [
        ("-frames:v", "1"),
        ("-vf", "setfield=tff"),
        ("-c:v", "mpeg2video"),
        ("-dct", "int"),
        ("-idct", "simple"),
        ("-threads", "1"),
        ("-flags", "+bitexact+ildct"),
        ("-fflags", "+bitexact"),
        ("-g", "1"),
        ("-bf", "0"),
        ("-q:v", &QUANTISER.to_string()),
        ("-maxrate", &standard.max_video_bitrate().to_string()),
        ("-bufsize", &VBV_BUFFER_BITS.to_string()),
        ("-aspect", "4:3"),
        ("-video_format", video_format),
        ("-color_primaries", primaries),
        ("-color_trc", transfer),
        ("-colorspace", matrix),
        ("-color_range", "tv"),
        ("-f", "mpeg2video"),
    ];
    args.into_iter()
        .flat_map(|(k, v)| [k.to_owned(), v.to_owned()])
        .collect()
}

/// The hash of a picture's size and pixels.
pub(crate) fn pixels_digest(image: &RgbImage) -> Digest {
    let (width, height) = image.dimensions();
    let mut bytes = Vec::with_capacity(8 + image.as_raw().len());
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend(image.as_raw());
    Digest::of_bytes(&bytes)
}

/// The cache run that encodes `image` for `standard` with `ffmpeg`.
pub fn still_run(image: &RgbImage, standard: VideoStandard, ffmpeg: &ExternalTool) -> StageRun {
    StageRun::new(STAGE, STAGE_VERSION)
        .input("pixels", pixels_digest(image))
        .setting("video_standard", standard.name())
        .setting("scale_filter", SCALE_FILTER_NAME)
        .setting("conversion", CONVERSION_NAME)
        .setting("encoder_args", encoder_args(standard).join(" "))
        .external_tool(ffmpeg)
}

/// Encodes `image`, a decoded card still, for `standard` with `ffmpeg` (the pinned
/// `ffmpeg` tool), or returns the still already in `cache`.
pub fn encode_still(
    cache: &Cache,
    ffmpeg: &ExternalTool,
    image: &RgbImage,
    standard: VideoStandard,
) -> Result<EncodedStill> {
    let run = still_run(image, standard, ffmpeg);
    let key = run.key();
    if let Some(entry) = cache.lookup(&run)? {
        return encoded(entry.files_dir().join(STILL_FILE), key);
    }
    let frame = still_frame(image, standard)?;
    let yuv = Yuv420::from_rgb(&frame).expect("frame sizes are even");
    let pending = cache.begin(&run)?;
    let dir = pending.files_dir();
    let raw = dir.join(RAW_FILE);
    let output = dir.join(STILL_FILE);
    fs::write(&raw, yuv.to_bytes()).map_err(|source| Error::Io {
        path: raw.clone(),
        source,
    })?;
    run_ffmpeg(ffmpeg, &raw, &output, standard)?;
    end_sequence(&output)?;
    fs::remove_file(&raw).map_err(|source| Error::Io {
        path: raw.clone(),
        source,
    })?;
    let bytes = file_size(&output)?;
    let limit = u64::from(VBV_BUFFER_BITS / 8);
    if bytes > limit {
        return Err(Error::StillTooLarge { bytes, limit });
    }
    let entry = pending.commit()?;
    encoded(entry.files_dir().join(STILL_FILE), key)
}

fn encoded(path: PathBuf, key: Digest) -> Result<EncodedStill> {
    let bytes = file_size(&path)?;
    Ok(EncodedStill { path, bytes, key })
}

/// The MPEG-2 `sequence_end_code`.
const SEQUENCE_END_CODE: [u8; 4] = [0, 0, 1, 0xB7];

/// Appends [`SEQUENCE_END_CODE`] to the stream at `path` unless it already ends with it.
pub(crate) fn end_sequence(path: &Path) -> Result<()> {
    let io = |source| Error::Io {
        path: path.to_owned(),
        source,
    };
    let mut stream = fs::read(path).map_err(io)?;
    if !stream.ends_with(&SEQUENCE_END_CODE) {
        stream.extend(SEQUENCE_END_CODE);
        fs::write(path, stream).map_err(io)?;
    }
    Ok(())
}

pub(crate) fn file_size(path: &Path) -> Result<u64> {
    fs::metadata(path)
        .map(|m| m.len())
        .map_err(|source| Error::Io {
            path: path.to_owned(),
            source,
        })
}

/// `file:` followed by `path`, so that a path that looks like a URL or an option is
/// not read as one.
pub(crate) fn file_url(path: &Path) -> std::ffi::OsString {
    let mut url = std::ffi::OsString::from("file:");
    url.push(path.as_os_str());
    url
}

fn run_ffmpeg(
    ffmpeg: &ExternalTool,
    raw: &Path,
    output: &Path,
    standard: VideoStandard,
) -> Result<()> {
    let frame = standard.frame_size();
    let output_status = ffmpeg
        .command()
        .args(["-v", "error", "-hide_banner", "-nostdin", "-y"])
        .args(["-f", "rawvideo", "-pixel_format", "yuv420p"])
        .arg("-video_size")
        .arg(format!("{}x{}", frame.width, frame.height))
        .arg("-framerate")
        .arg(standard.frame_rate().to_string())
        .args(["-color_range", "tv", "-i"])
        .arg(file_url(raw))
        .args(encoder_args(standard))
        .arg(file_url(output))
        .stdin(Stdio::null())
        .output()
        .map_err(|source| Error::Spawn {
            tool: ffmpeg.name().to_owned(),
            path: raw.to_owned(),
            source,
        })?;
    if !output_status.status.success() {
        return Err(Error::Failed {
            tool: ffmpeg.name().to_owned(),
            path: raw.to_owned(),
            status: output_status.status.to_string(),
            stderr: String::from_utf8_lossy(&output_status.stderr)
                .trim()
                .to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgb;

    #[test]
    fn frames_have_black_bars_around_the_scaled_picture() {
        let white = RgbImage::from_pixel(544, 333, Rgb([255, 255, 255]));
        for (standard, top, bottom) in [
            (VideoStandard::Pal, 48, 528),
            (VideoStandard::Ntsc, 40, 440),
        ] {
            let frame = still_frame(&white, standard).unwrap();
            let size = standard.frame_size();
            assert_eq!(frame.dimensions(), (size.width, size.height));
            for (x, y, pixel) in frame.enumerate_pixels() {
                let expected = if (top..bottom).contains(&y) { 255 } else { 0 };
                assert_eq!(pixel.0, [expected; 3], "{standard} {x},{y}");
            }
        }
    }

    #[test]
    fn empty_pictures_are_an_error() {
        assert!(still_frame(&RgbImage::new(0, 0), VideoStandard::Pal).is_err());
    }

    #[test]
    fn encoder_args_follow_the_standard() {
        let pal = encoder_args(VideoStandard::Pal).join(" ");
        let ntsc = encoder_args(VideoStandard::Ntsc).join(" ");
        assert!(pal.contains("-video_format pal -color_primaries bt470bg"));
        assert!(ntsc.contains("-video_format ntsc -color_primaries smpte170m"));
        for args in [pal, ntsc] {
            assert!(args.contains("-c:v mpeg2video -dct int -idct simple -threads 1"));
            assert!(args.contains("-threads 1 -flags +bitexact+ildct -fflags +bitexact"));
            assert!(args.contains("-maxrate 9800000 -bufsize 1835008 -aspect 4:3"));
        }
    }

    #[test]
    fn pixels_digest_sees_size_and_content() {
        let a = RgbImage::new(4, 2);
        let b = RgbImage::new(2, 4);
        let mut c = RgbImage::new(4, 2);
        c.put_pixel(3, 1, Rgb([0, 0, 1]));
        assert_eq!(pixels_digest(&a), pixels_digest(&RgbImage::new(4, 2)));
        assert_ne!(pixels_digest(&a), pixels_digest(&b));
        assert_ne!(pixels_digest(&a), pixels_digest(&c));
    }
}
