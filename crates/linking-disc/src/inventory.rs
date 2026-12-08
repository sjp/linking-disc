//! The `inventory` command: a manifest of every file on the disc, every resource type in
//! the Mohawk archives and every movie, so that the formats can be studied from facts.
//!
//! It runs `extract` first (a cache hit if that is already done), then reads the
//! extracted archives and movies and writes `inventory.json` to its own cache entry.
//! Only names, counts, sizes and the first few bytes of resources are recorded, never
//! resource contents; the output still lives in `work/`, since it is derived from the
//! disc.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result};
use ld_cache::{Cache, Digest, ExternalTool, Json, StageRun};
use ld_mohawk::{Archive, TypeSummary};
use ld_source::{ARCHIVES, Extraction, InputIdentity, SourceIso};
use serde_json::Value;

use crate::extract;
use crate::source::Source;
use crate::tools::Tools;

/// Name of the stage in the work cache.
const STAGE: &str = "inventory";

/// Bump whenever the inventory changes for the same image and tools.
const STAGE_VERSION: u32 = 1;

/// The output file, in the entry's `files/` directory.
const OUTPUT: &str = "inventory.json";

/// Version of the layout of [`OUTPUT`], written in it as `format`.
const FORMAT: u64 = 1;

/// The age that files outside [`AGES`] are counted under.
const OTHER_AGE: &str = "other";

/// The ages, with their archives and movie directories (extracted paths). Everything
/// else (the intro, credits, help and system archives, the intro movies and the movies
/// at the top of `qtw/`) is counted under [`OTHER_AGE`].
const AGES: [(&str, &str, &[&str]); 6] = [
    (
        "channelwood",
        "channel.dat",
        &["qtw/channel/", "qtw/channel2/"],
    ),
    ("dni", "dunny.dat", &["qtw/dunny/"]),
    ("mechanical", "mechan.dat", &["qtw/mech/"]),
    ("myst", "myst.dat", &["qtw/myst/"]),
    ("selenitic", "selen.dat", &["qtw/selen/"]),
    ("stoneship", "stone.dat", &["qtw/stone/"]),
];

/// The age an extracted file is counted under.
fn age_of(output_path: &str) -> &'static str {
    AGES.iter()
        .find(|(_, archive, movie_dirs)| {
            output_path == *archive || movie_dirs.iter().any(|dir| output_path.starts_with(dir))
        })
        .map_or(OTHER_AGE, |(age, ..)| age)
}

fn is_archive(file: &Extraction) -> bool {
    ARCHIVES
        .iter()
        .any(|archive| archive.eq_ignore_ascii_case(&file.source_path))
}

/// Runs the inventory of `source` under `work` and prints a summary, or the JSON if
/// `json` is set. Progress goes to stderr.
pub fn run(source: &Source, tools: &Tools, work: &Path, json: bool) -> Result<()> {
    let extracted = extract::ensure(source, work)?;
    eprintln!("{}", extracted.describe());

    let iso = SourceIso::open(&source.path)
        .with_context(|| format!("cannot read the source image {}", source.path.display()))?;
    let selection = iso.extraction()?;
    let has_movies = selection.files.iter().any(|f| !is_archive(f));
    let ffprobe = has_movies.then(|| tools.get("ffprobe")).transpose()?;

    let mut run =
        StageRun::new(STAGE, STAGE_VERSION).input("source", Digest(source.identity.sha256().0));
    if let Some(ffprobe) = &ffprobe {
        run = run.external_tool(ffprobe);
    }
    let cache = Cache::new(work);
    let entry = match cache.lookup(&run)? {
        Some(entry) => {
            eprintln!("inventory: up to date in {}", entry.dir().display());
            entry
        }
        None => {
            let inventory = build(
                source,
                &iso,
                &selection.files,
                &selection.missing_archives,
                &extracted.entry.files_dir(),
                ffprobe.as_ref(),
            )?;
            let pending = cache.begin(&run)?;
            let path = pending.files_dir().join(OUTPUT);
            fs::write(&path, inventory.to_pretty_string())
                .with_context(|| format!("cannot write {}", path.display()))?;
            let entry = pending.commit()?;
            eprintln!("inventory: written to {}", entry.dir().display());
            entry
        }
    };

    let path = entry.files_dir().join(OUTPUT);
    let text =
        fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
    if json {
        print!("{text}");
    } else {
        let value: Value = serde_json::from_str(&text)
            .with_context(|| format!("cannot parse {}", path.display()))?;
        print!("{}", summary(&value, &path));
    }
    Ok(())
}

/// The inventory as JSON.
fn build(
    source: &Source,
    iso: &SourceIso<File>,
    selected: &[Extraction],
    missing_archives: &[&str],
    extracted: &Path,
    ffprobe: Option<&ExternalTool>,
) -> Result<Json> {
    let used: BTreeMap<&str, &Extraction> = selected
        .iter()
        .map(|f| (f.source_path.as_str(), f))
        .collect();
    let mut disc_bytes = 0;
    let files: Vec<Json> = iso
        .files()
        .map(|file| {
            disc_bytes += file.size();
            Json::object()
                .with("path", file.path.as_str())
                .with("size", file.size())
                .with("used", used.contains_key(file.path.as_str()))
        })
        .collect();
    let file_count = files.len() as u64;

    let mut ages: BTreeMap<&str, AgeTotals> = BTreeMap::new();
    let mut archives = BTreeMap::new();
    let mut movies = BTreeMap::new();
    for file in selected {
        let age = age_of(&file.output_path);
        let totals = ages.entry(age).or_default();
        let path = extracted.join(&file.output_path);
        let record = Json::object()
            .with("age", age)
            .with("original_path", file.source_path.as_str())
            .with("size", file.size());
        if is_archive(file) {
            totals.archive_bytes += file.size();
            totals.archives += 1;
            let summaries = summarize_archive(&path)
                .with_context(|| format!("cannot read the archive {}", file.source_path))?;
            let resources: usize = summaries.iter().map(|s| s.count).sum();
            let types: Vec<Json> = summaries.iter().map(type_json).collect();
            archives.insert(
                file.output_path.clone(),
                record
                    .with("resource_count", resources as u64)
                    .with("types", types),
            );
        } else {
            totals.movie_bytes += file.size();
            totals.movies += 1;
            let ffprobe = ffprobe.expect("ffprobe is found when there are movies");
            let info = ld_media::probe(ffprobe, &path)
                .with_context(|| format!("cannot probe the movie {}", file.source_path))?;
            movies.insert(
                file.output_path.clone(),
                record.with("info", info.to_json()),
            );
        }
    }

    let used_bytes: u64 = selected.iter().map(Extraction::size).sum();
    let ages: BTreeMap<&str, Json> = ages.iter().map(|(age, t)| (*age, t.to_json())).collect();
    let totals = Json::object()
        .with("ages", ages)
        .with("disc_bytes", disc_bytes)
        .with("disc_files", file_count)
        .with("used_bytes", used_bytes)
        .with("used_files", selected.len() as u64);
    Ok(Json::object()
        .with("archives", archives)
        .with("files", files)
        .with("format", FORMAT)
        .with("input", identity_json(&source.identity))
        .with("missing_archives", missing_archives.to_vec())
        .with("movies", movies)
        .with("totals", totals))
}

#[derive(Default)]
struct AgeTotals {
    archives: u64,
    archive_bytes: u64,
    movies: u64,
    movie_bytes: u64,
}

impl AgeTotals {
    fn to_json(&self) -> Json {
        Json::object()
            .with("archives", self.archives)
            .with("archive_bytes", self.archive_bytes)
            .with("movies", self.movies)
            .with("movie_bytes", self.movie_bytes)
            .with("bytes", self.archive_bytes + self.movie_bytes)
    }
}

fn summarize_archive(path: &Path) -> Result<Vec<TypeSummary>> {
    let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    Ok(Archive::open(BufReader::new(file))?.summarize()?)
}

fn type_json(summary: &TypeSummary) -> Json {
    let prefixes: Vec<Json> = summary
        .prefixes
        .iter()
        .map(|p| {
            Json::object()
                .with("bytes", hex(&p.bytes))
                .with("count", p.count as u64)
        })
        .collect();
    Json::object()
        .with("tag", summary.tag.to_string())
        .with("count", summary.count as u64)
        .with("named", summary.named as u64)
        .with("total_size", summary.total_size)
        .with("min_size", summary.min_size)
        .with("max_size", summary.max_size)
        .with("sample", hex(&summary.sample))
        .with("prefixes", prefixes)
        .with("distinct_prefixes", summary.distinct_prefixes as u64)
}

pub fn identity_json(identity: &InputIdentity) -> Json {
    match identity {
        InputIdentity::Known(known) => Json::object()
            .with("known", true)
            .with("id", known.id)
            .with("description", known.description)
            .with("volume_id", known.volume_id)
            .with("size", known.size)
            .with("sha256", known.sha256),
        InputIdentity::Unknown { size, sha256 } => Json::object()
            .with("known", false)
            .with("size", *size)
            .with("sha256", sha256.to_string()),
    }
}

/// Lower-case hex, without separators.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, b| {
        write!(out, "{b:02x}").unwrap();
        out
    })
}

/// The human-readable summary of an inventory read back from `path`.
fn summary(inventory: &Value, path: &Path) -> String {
    let mut out = String::new();
    let num = |v: &Value| v.as_u64().unwrap_or_default();
    let text = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Null => "-".to_owned(),
        other => other.to_string(),
    };

    let input = &inventory["input"];
    if input["known"].as_bool() == Some(true) {
        writeln!(
            out,
            "Input: {} ({})",
            text(&input["id"]),
            text(&input["description"])
        )
        .unwrap();
    } else {
        writeln!(
            out,
            "Input: unknown image, SHA-256 {}",
            text(&input["sha256"])
        )
        .unwrap();
    }
    let totals = &inventory["totals"];
    writeln!(
        out,
        "Disc: {} files, {} bytes; {} files, {} bytes used",
        num(&totals["disc_files"]),
        num(&totals["disc_bytes"]),
        num(&totals["used_files"]),
        num(&totals["used_bytes"]),
    )
    .unwrap();

    let empty = serde_json::Map::new();
    for (name, archive) in inventory["archives"].as_object().unwrap_or(&empty) {
        writeln!(
            out,
            "\n{name} ({}, {} bytes, {} resources)",
            text(&archive["age"]),
            num(&archive["size"]),
            num(&archive["resource_count"]),
        )
        .unwrap();
        let mut rows = vec![
            [
                "type", "count", "named", "total", "min", "max", "sample", "prefixes",
            ]
            .map(str::to_owned),
        ];
        for t in archive["types"].as_array().map_or(&[][..], Vec::as_slice) {
            rows.push([
                text(&t["tag"]),
                text(&t["count"]),
                text(&t["named"]),
                text(&t["total_size"]),
                text(&t["min_size"]),
                text(&t["max_size"]),
                text(&t["sample"]),
                text(&t["distinct_prefixes"]),
            ]);
        }
        table(&mut out, &rows);
    }

    let movies = inventory["movies"].as_object().unwrap_or(&empty);
    if !movies.is_empty() {
        let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
        for movie in movies.values() {
            *kinds.entry(movie_kind(&movie["info"])).or_default() += 1;
        }
        writeln!(out, "\nMovies: {}", movies.len()).unwrap();
        let mut rows = vec![["count", "streams"].map(str::to_owned)];
        rows.extend(
            kinds
                .into_iter()
                .map(|(kind, count)| [count.to_string(), kind]),
        );
        table(&mut out, &rows);
    }

    writeln!(out, "\nBytes per age").unwrap();
    let mut rows = vec![
        [
            "age",
            "archives",
            "archive bytes",
            "movies",
            "movie bytes",
            "bytes",
        ]
        .map(str::to_owned),
    ];
    for (age, t) in totals["ages"].as_object().unwrap_or(&empty) {
        rows.push([
            age.clone(),
            text(&t["archives"]),
            text(&t["archive_bytes"]),
            text(&t["movies"]),
            text(&t["movie_bytes"]),
            text(&t["bytes"]),
        ]);
    }
    table(&mut out, &rows);

    let missing = inventory["missing_archives"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    if !missing.is_empty() {
        let names: Vec<String> = missing.iter().map(text).collect();
        writeln!(out, "\nMissing archives: {}", names.join(", ")).unwrap();
    }
    writeln!(out, "\nFull inventory: {}", path.display()).unwrap();
    out
}

/// A short description of a movie's streams, such as `video cinepak, audio qdm2
/// 22050 Hz 1 ch`.
fn movie_kind(info: &Value) -> String {
    let codec = |s: &Value| s["codec"].as_str().unwrap_or("?").to_owned();
    let num = |v: &Value| v.as_u64().map_or("?".to_owned(), |n| n.to_string());
    let streams: Vec<String> = info["streams"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|s| match s["kind"].as_str() {
            Some("video") => format!("video {}", codec(s)),
            Some("audio") => format!(
                "audio {} {} Hz {} ch",
                codec(s),
                num(&s["sample_rate"]),
                num(&s["channels"])
            ),
            _ => format!("{} {}", s["other_kind"].as_str().unwrap_or("?"), codec(s)),
        })
        .collect();
    if streams.is_empty() {
        "no streams".to_owned()
    } else {
        streams.join(", ")
    }
}

/// Writes `rows` as a table with left-aligned columns, the first row as the header.
fn table<const N: usize>(out: &mut String, rows: &[[String; N]]) {
    let mut widths = [0; N];
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    for row in rows {
        let mut line = String::new();
        for (i, (cell, width)) in row.iter().zip(widths).enumerate() {
            if i + 1 == N {
                line.push_str(cell);
            } else {
                write!(line, "{cell:width$}  ").unwrap();
            }
        }
        writeln!(out, "  {}", line.trim_end()).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_counted_under_their_age() {
        assert_eq!(age_of("myst.dat"), "myst");
        assert_eq!(age_of("dunny.dat"), "dni");
        assert_eq!(age_of("qtw/channel2/x.mov"), "channelwood");
        assert_eq!(age_of("qtw/mech/x.mov"), "mechanical");
        assert_eq!(age_of("qtw/myst flyby.mov"), OTHER_AGE);
        assert_eq!(age_of("qtw/mystery/x.mov"), OTHER_AGE);
        assert_eq!(age_of("intro.dat"), OTHER_AGE);
    }

    #[test]
    fn hex_is_lower_case_without_separators() {
        assert_eq!(hex(&[0x00, 0xab, 0x7f]), "00ab7f");
        assert_eq!(hex(&[]), "");
    }
}
