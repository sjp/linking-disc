//! Encodes synthetic sounds, made at test time, as AC-3 and decodes them again with the
//! pinned ffmpeg. Skipped, with a message, where ffmpeg is not installed.

use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use ld_cache::{Cache, Error as CacheError, ExternalTool, ToolPin};
use ld_ir::VideoStandard;
use ld_media::{
    AC3_FRAME_BYTES, AC3_FRAME_SAMPLES, EncodedSound, SAMPLE_RATE, Sound, encode_mixed,
    encode_sound,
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

/// The rate of the game's sound resources.
const SOURCE_RATE: u32 = 22_050;

/// `seconds` of a 440 Hz sine at `amplitude` (of full scale), 16-bit, at `rate`.
fn sine(rate: u32, seconds: f64, amplitude: f64) -> Vec<i16> {
    let n = (f64::from(rate) * seconds).round() as usize;
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(rate);
            (amplitude * 32767.0 * (2.0 * PI * 440.0 * t).sin()).round() as i16
        })
        .collect()
}

/// `samples` as a RIFF WAVE file, 16-bit mono at `rate`, as a sound resource holds.
fn wave(rate: u32, samples: &[i16]) -> Vec<u8> {
    let data = u32::try_from(samples.len() * 2).unwrap();
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// The root mean square of `samples`, of full scale.
fn rms(samples: &[i16]) -> f64 {
    let sum: f64 = samples
        .iter()
        .map(|&s| (f64::from(s) / 32767.0).powi(2))
        .sum();
    (sum / samples.len() as f64).sqrt()
}

/// Decodes the AC-3 stream at `path` to 16-bit samples at 48 kHz.
fn decode(ffmpeg: &ExternalTool, path: &Path) -> Vec<i16> {
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-nostdin", "-f", "ac3", "-i"])
        .arg(path)
        .args(["-f", "s16le", "-"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
        .stdout
        .chunks(2)
        .map(|s| i16::from_le_bytes([s[0], s[1]]))
        .collect()
}

/// Checks that `encoded`, decoded, is mono AC-3 frames lasting `seconds` (plus the
/// encoder's delay and padding) with the level `level`, within 0.2 dB.
fn check_survives(ffmpeg: &ExternalTool, encoded: &EncodedSound, seconds: f64, level: f64) {
    assert_eq!(encoded.bytes, encoded.frames * AC3_FRAME_BYTES as u64);
    let decoded = decode(ffmpeg, &encoded.path);
    assert_eq!(
        decoded.len() as u64,
        encoded.frames * u64::from(AC3_FRAME_SAMPLES),
        "mono, every frame decoded"
    );
    let source = (seconds * f64::from(SAMPLE_RATE)).round() as i64;
    let extra = decoded.len() as i64 - source;
    // The encoder's 256 samples of delay, and the last frame's padding.
    assert!(
        (256..256 + i64::from(AC3_FRAME_SAMPLES)).contains(&extra),
        "{} samples for {source}",
        decoded.len()
    );
    // The level of the sound, away from its edges.
    let middle = &decoded[SAMPLE_RATE as usize / 4..(source as usize - SAMPLE_RATE as usize / 4)];
    let db = 20.0 * (rms(middle) / level).log10();
    assert!(db.abs() < 0.2, "level off by {db:.2} dB");
}

#[test]
fn a_sound_encodes_the_same_twice_and_once_for_both_standards() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let dir = ScratchDir::new("ld-media-sound-twice");
    let bytes = wave(SOURCE_RATE, &sine(SOURCE_RATE, 1.0, 0.25));
    let first = encode_sound(&Cache::new(dir.join("a")), &ffmpeg, Sound::Wave(&bytes)).unwrap();
    let second = encode_sound(&Cache::new(dir.join("b")), &ffmpeg, Sound::Wave(&bytes)).unwrap();
    assert_eq!(first.key, second.key);
    assert_eq!(
        fs::read(&first.path).unwrap(),
        fs::read(&second.path).unwrap()
    );
    // The stage knows no standard: both standards' discs take the one cached encode.
    let cache = Cache::new(dir.join("a"));
    let per_standard: Vec<EncodedSound> = [VideoStandard::Pal, VideoStandard::Ntsc]
        .iter()
        .map(|_| encode_sound(&cache, &ffmpeg, Sound::Wave(&bytes)).unwrap())
        .collect();
    assert_eq!(per_standard[0], first, "a cache hit");
    assert_eq!(per_standard[1], first, "a cache hit");
}

#[test]
fn a_sound_resource_keeps_its_length_and_level() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let dir = ScratchDir::new("ld-media-sound-level");
    let cache = Cache::new(dir.join("cache"));
    for (seconds, amplitude) in [(2.5, 0.25), (1.3, 0.05)] {
        let bytes = wave(SOURCE_RATE, &sine(SOURCE_RATE, seconds, amplitude));
        let encoded = encode_sound(&cache, &ffmpeg, Sound::Wave(&bytes)).unwrap();
        check_survives(&ffmpeg, &encoded, seconds, amplitude / 2f64.sqrt());
    }
}

/// Writes a QuickTime movie of `seconds` of black pictures with a 440 Hz sine at
/// `amplitude` in `channels` channels at 22,050 Hz, coded with `codec`.
fn movie(
    ffmpeg: &ExternalTool,
    dir: &Path,
    codec: &str,
    channels: u32,
    seconds: f64,
    amplitude: f64,
) -> PathBuf {
    let path = dir.join(format!("{codec}-{channels}.mov"));
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i"])
        .arg(format!("color=black:s=64x48:r=10:d={seconds}"))
        .args(["-f", "lavfi", "-i"])
        .arg(format!(
            "aevalsrc={amplitude}*sin(2*PI*440*t):s={SOURCE_RATE}:d={seconds}:c={}",
            if channels == 1 { "mono" } else { "stereo" }
        ))
        .args(["-c:v", "qtrle", "-c:a", codec, "-f", "mov"])
        .arg(&path)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    path
}

#[test]
fn movie_soundtracks_keep_their_length_and_level() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let dir = ScratchDir::new("ld-media-sound-movie");
    let cache = Cache::new(dir.join("cache"));
    // The codecs of the game's movies that ffmpeg can write; a stereo track is mixed
    // down to mono, half of each channel, so the same sine in both keeps its level.
    for (codec, channels) in [("adpcm_ima_qt", 1), ("pcm_u8", 1), ("pcm_s16be", 2)] {
        let path = movie(&ffmpeg, &dir, codec, channels, 2.0, 0.25);
        let encoded = encode_sound(&cache, &ffmpeg, Sound::Movie(&path)).unwrap();
        check_survives(&ffmpeg, &encoded, 2.0, 0.25 / 2f64.sqrt());
    }
}

/// Checks that `encoded`, decoded, lasts `seconds` within one AC-3 frame, after the
/// encoder's delay: a part is cut from the source's decoded samples, whose packets may
/// not start where the part does.
fn check_part(ffmpeg: &ExternalTool, encoded: &EncodedSound, seconds: f64) {
    let decoded = decode(ffmpeg, &encoded.path);
    let source = (seconds * f64::from(SAMPLE_RATE)).round() as i64 + 256;
    let frame = i64::from(AC3_FRAME_SAMPLES);
    let length = decoded.len() as i64;
    assert!(
        (source - frame..source + frame).contains(&length),
        "{length} samples for {source}"
    );
}

#[test]
fn a_part_of_a_soundtrack_lasts_the_part() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let dir = ScratchDir::new("ld-media-sound-part");
    let cache = Cache::new(dir.join("cache"));
    let path = movie(&ffmpeg, &dir, "adpcm_ima_qt", 1, 3.0, 0.25);
    let whole = encode_sound(&cache, &ffmpeg, Sound::Movie(&path)).unwrap();
    let part = encode_sound(
        &cache,
        &ffmpeg,
        Sound::MoviePart {
            path: &path,
            from_millis: 500,
            to_millis: Some(2000),
        },
    )
    .unwrap();
    check_part(&ffmpeg, &part, 1.5);
    assert_ne!(part.key, whole.key);
    // To the end.
    let rest = encode_sound(
        &cache,
        &ffmpeg,
        Sound::MoviePart {
            path: &path,
            from_millis: 1000,
            to_millis: None,
        },
    )
    .unwrap();
    check_part(&ffmpeg, &rest, 2.0);
}

#[test]
fn sounds_mixed_add_up_from_their_starts_for_as_long_as_the_longest() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let dir = ScratchDir::new("ld-media-sound-mixed");
    let cache = Cache::new(dir.join("cache"));
    // A 3 s soundtrack and a 1 s sound over its start: the same sine, in phase, so their
    // levels add up while both play.
    let path = movie(&ffmpeg, &dir, "adpcm_ima_qt", 1, 3.0, 0.2);
    let click = wave(SOURCE_RATE, &sine(SOURCE_RATE, 1.0, 0.1));
    let mixed = encode_mixed(&cache, &ffmpeg, Some(Sound::Movie(&path)), &[&click]).unwrap();
    check_part(&ffmpeg, &mixed, 3.0);
    let decoded = decode(&ffmpeg, &mixed.path);
    let rate = SAMPLE_RATE as usize;
    let level = |from: f64, to: f64| {
        rms(&decoded[(from * rate as f64) as usize..(to * rate as f64) as usize])
    };
    let db = |got: f64, want: f64| 20.0 * (got / want).log10();
    assert!(db(level(0.25, 0.75), 0.3 / 2f64.sqrt()).abs() < 0.3);
    assert!(db(level(1.5, 2.5), 0.2 / 2f64.sqrt()).abs() < 0.3);
    // Encoded once; a different sound is another stream.
    let again = encode_mixed(&cache, &ffmpeg, Some(Sound::Movie(&path)), &[&click]).unwrap();
    assert_eq!(again, mixed);
    // With no soundtrack, the added sounds alone, as long as the longer.
    let long = wave(SOURCE_RATE, &sine(SOURCE_RATE, 2.0, 0.1));
    let alone = encode_mixed(&cache, &ffmpeg, None, &[&click, &long]).unwrap();
    assert_ne!(alone.key, mixed.key);
    check_part(&ffmpeg, &alone, 2.0);
}

#[test]
fn a_cue_lasts_its_cut_and_fades_out() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let dir = ScratchDir::new("ld-media-sound-cue");
    let cache = Cache::new(dir.join("cache"));
    let bytes = wave(SOURCE_RATE, &sine(SOURCE_RATE, 3.0, 0.25));
    let cue = Sound::WaveCut {
        bytes: &bytes,
        millis: 2000,
        fade_millis: 500,
    };
    let encoded = encode_sound(&cache, &ffmpeg, cue).unwrap();
    check_part(&ffmpeg, &encoded, 2.0);
    let decoded = decode(&ffmpeg, &encoded.path);
    let rate = SAMPLE_RATE as usize;
    // Full before the fade, and a fraction of it over its last tenth of a second.
    let full = rms(&decoded[rate / 2..rate]);
    let end = rms(&decoded[rate * 19 / 10..rate * 2]);
    assert!(full > 0.15, "{full}");
    assert!(end < full / 4.0, "{end} at the end, {full} before the fade");
    // Another cut of the same sound is another encode.
    let longer = Sound::WaveCut {
        bytes: &bytes,
        millis: 2500,
        fade_millis: 500,
    };
    assert_ne!(
        encode_sound(&cache, &ffmpeg, longer).unwrap().key,
        encoded.key
    );
}

#[test]
fn a_looped_part_plays_on_past_the_sound_and_fades_in_and_out() {
    let Some(ffmpeg) = tool("ffmpeg") else {
        return;
    };
    let dir = ScratchDir::new("ld-media-sound-looped");
    let cache = Cache::new(dir.join("cache"));
    let bytes = wave(SOURCE_RATE, &sine(SOURCE_RATE, 0.8, 0.25));
    let looped = Sound::WaveLooped {
        bytes: &bytes,
        from_millis: 500,
        millis: 3000,
        fade_in_millis: 500,
        fade_millis: 500,
    };
    let encoded = encode_sound(&cache, &ffmpeg, looped).unwrap();
    check_part(&ffmpeg, &encoded, 3.0);
    let decoded = decode(&ffmpeg, &encoded.path);
    let rate = SAMPLE_RATE as usize;
    // Quiet at its start and end, and full in between, long past the sound's 0.8 s.
    let start = rms(&decoded[..rate / 20]);
    let full = rms(&decoded[rate * 3 / 2..rate * 5 / 2]);
    let end = rms(&decoded[rate * 29 / 10..rate * 3]);
    assert!(full > 0.15, "{full}");
    assert!(
        start < full / 4.0,
        "{start} at the start, {full} after the fade"
    );
    assert!(end < full / 4.0, "{end} at the end, {full} before the fade");
    // Another part of the same sound is another encode.
    let later = Sound::WaveLooped {
        bytes: &bytes,
        from_millis: 0,
        millis: 3000,
        fade_in_millis: 500,
        fade_millis: 500,
    };
    assert_ne!(
        encode_sound(&cache, &ffmpeg, later).unwrap().key,
        encoded.key
    );
}
