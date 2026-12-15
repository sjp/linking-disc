//! `debug encode-sounds`: encodes sounds and movie soundtracks as AC-3, through the work
//! cache, and reports each one's size, rate and signal-to-noise ratio, to compare with
//! the trial encodes of `docs/media.md`.

use std::fmt::Write as _;
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use ld_cache::{Cache, ExternalTool};
use ld_media::{EncodedSound, SAMPLE_RATE, Sound, encode_sound, sound_args};
use ld_mohawk::Tag;
use ld_myst::movie_name;

use crate::extract;
use crate::pipeline::map_in_order;
use crate::source::Source;
use crate::tools::Tools;

/// The archives whose sounds are sampled by default: of each, its longest music (a
/// sound whose name starts with `mu`), its longest other sound and its shortest sound.
pub const SOUND_ARCHIVES: [&str; 3] = ["myst", "selen", "mechan"];

/// The movies whose soundtracks are sampled by default: every codec, both stereo
/// soundtracks, and short and long QDesign ones.
pub const MOVIE_SAMPLES: [&str; 6] = [
    "intro/intro",
    "intro/broder",
    "intro/intro2",
    "channel/holosmsg",
    "channel/templalt",
    "dunny/atrus2",
];

/// The samples the encoder delays a sound by.
const ENCODER_DELAY: usize = 256;

/// One sound to encode.
enum Item {
    /// A sound resource: its archive, name and bytes.
    Wave {
        archive: String,
        name: String,
        bytes: Vec<u8>,
    },
    /// A movie's soundtrack: its name and file.
    Movie { name: String, path: PathBuf },
}

impl Item {
    fn label(&self) -> String {
        match self {
            Item::Wave { archive, name, .. } => format!("{archive}:{name}"),
            Item::Movie { name, .. } => format!("{name}.mov"),
        }
    }
}

/// Encodes `sounds` (`archive:name`) and the soundtracks of `movies` (by default, the
/// samples of [`SOUND_ARCHIVES`] and [`MOVIE_SAMPLES`]) in a pool of `jobs` threads,
/// and writes each one's size, rate and signal-to-noise ratio to
/// `work/debug/encode-sounds/report.tsv`. The streams stay in the work cache.
pub fn encode_sounds(
    source: &Source,
    tools: &Tools,
    work: &Path,
    sounds: &[String],
    movies: &[String],
    jobs: NonZeroUsize,
) -> Result<()> {
    let extracted = extract::ensure(source, work)?;
    eprintln!("{}", extracted.describe());
    let files = extracted.entry.files_dir();
    let ffmpeg = tools.get("ffmpeg")?;
    let msnd = Tag(*b"MSND");

    let defaults = sounds.is_empty() && movies.is_empty();
    let mut wanted: Vec<(String, String)> = Vec::new();
    for sound in sounds {
        let (archive, name) = sound
            .split_once(':')
            .with_context(|| format!("a sound is `archive:name`, not {sound:?}"))?;
        wanted.push((archive.to_owned(), name.to_owned()));
    }
    if defaults {
        for archive in SOUND_ARCHIVES {
            let opened = extract::open_archive(&extracted.entry, archive)?;
            let mut named: Vec<(u32, &str)> = opened
                .resources(msnd)
                .iter()
                .filter_map(|r| Some((r.size(), r.name()?)))
                .collect();
            named.sort();
            let music = named.iter().rev().find(|(_, n)| n.starts_with("mu"));
            let other = named.iter().rev().find(|(_, n)| !n.starts_with("mu"));
            let shortest = named.first();
            for (_, name) in [music, other, shortest].into_iter().flatten() {
                wanted.push((archive.to_owned(), (*name).to_owned()));
            }
        }
    }
    let mut items = Vec::new();
    for (archive, name) in wanted {
        let mut opened = extract::open_archive(&extracted.entry, &archive)?;
        let bytes = opened
            .read_by_name(msnd, &name)
            .with_context(|| format!("cannot read {archive} MSND {name:?}"))?;
        items.push(Item::Wave {
            archive,
            name,
            bytes,
        });
    }
    let movie_names: Vec<String> = if defaults {
        MOVIE_SAMPLES.iter().map(|m| (*m).to_owned()).collect()
    } else {
        movies.iter().map(|m| movie_name(m)).collect()
    };
    for name in movie_names {
        let path = files.join("qtw").join(format!("{name}.mov"));
        if !path.is_file() {
            bail!("no movie {}", path.display());
        }
        items.push(Item::Movie { name, path });
    }

    let cache = Cache::new(work);
    let out_dir = work.join("debug/encode-sounds");
    fs::create_dir_all(&out_dir).with_context(|| format!("cannot create {}", out_dir.display()))?;
    let results = map_in_order(
        jobs,
        &items,
        || (),
        |_, item| {
            let sound = match item {
                Item::Wave { bytes, .. } => Sound::Wave(bytes),
                Item::Movie { path, .. } => Sound::Movie(path),
            };
            let encoded = encode_sound(&cache, &ffmpeg, sound)
                .with_context(|| format!("cannot encode {}", item.label()))?;
            let snr = snr(&ffmpeg, item, &encoded, &out_dir)
                .with_context(|| format!("cannot compare {}", item.label()))?;
            Ok((encoded, snr))
        },
    )?;

    let mut report = String::from("sound\tsource_bytes\tseconds\tbytes\tkbit_s\tsnr_db\n");
    for (item, (encoded, (source_bytes, seconds, snr))) in items.iter().zip(&results) {
        let rate = encoded.bytes as f64 * 8.0 / seconds / 1e3;
        let line = format!(
            "{}\t{source_bytes}\t{seconds:.2}\t{}\t{rate:.0}\t{snr:.1}",
            item.label(),
            encoded.bytes
        );
        println!("{line}");
        writeln!(report, "{line}").expect("writing to a string");
    }
    let path = out_dir.join("report.tsv");
    fs::write(&path, report).with_context(|| format!("cannot write {}", path.display()))?;
    println!("{} sounds; written to {}", items.len(), path.display());
    Ok(())
}

/// The size of `item`'s source (its sound resource, or its movie's audio as decoded at
/// its own rate), its length in seconds, and the signal-to-noise ratio of `encoded`,
/// decoded, against the source resampled to 48 kHz mono as the encoder's input is, in
/// dB. A sound resource is written to `dir` for ffmpeg to read, and removed again.
fn snr(
    ffmpeg: &ExternalTool,
    item: &Item,
    encoded: &EncodedSound,
    dir: &Path,
) -> Result<(u64, f64, f64)> {
    let scratch = dir.join(format!("{}.wav", encoded.key));
    let (input, source_bytes) = match item {
        Item::Wave { bytes, .. } => {
            fs::write(&scratch, bytes)?;
            (scratch.clone(), bytes.len() as u64)
        }
        Item::Movie { path, .. } => (path.clone(), fs::metadata(path)?.len()),
    };
    // The encoder's input: the arguments of the stage up to the codec.
    let args = sound_args();
    let codec = args
        .iter()
        .position(|a| a == "-c:a")
        .context("no codec among the arguments")?;
    let reference = pcm(ffmpeg, &input, &args[..codec])?;
    if matches!(item, Item::Wave { .. }) {
        fs::remove_file(&scratch)?;
    }
    let decoded = pcm(ffmpeg, &encoded.path, &[])?;
    let decoded = decoded.get(ENCODER_DELAY..).unwrap_or_default();
    let (mut signal, mut noise) = (0f64, 0f64);
    for (&r, &d) in reference.iter().zip(decoded) {
        let (r, d) = (f64::from(r), f64::from(d));
        signal += r * r;
        noise += (r - d) * (r - d);
    }
    let seconds = reference.len() as f64 / f64::from(SAMPLE_RATE);
    Ok((
        source_bytes,
        seconds,
        10.0 * (signal / noise.max(1.0)).log10(),
    ))
}

/// Decodes `input` with `args` to 16-bit samples.
fn pcm(ffmpeg: &ExternalTool, input: &Path, args: &[String]) -> Result<Vec<i16>> {
    let output = ffmpeg
        .command()
        .args(["-v", "error", "-nostdin", "-threads", "1", "-i"])
        .arg(input)
        .args(args)
        .args(["-f", "s16le", "-ac", "1", "-"])
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("cannot run {}", ffmpeg.name()))?;
    if !output.status.success() {
        bail!(
            "{} failed on {}: {}",
            ffmpeg.name(),
            input.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(output
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&s| i16::from_le_bytes(s))
        .collect())
}
