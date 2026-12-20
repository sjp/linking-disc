//! The `verify` command: rebuild in a fresh work cache and compare every stage with
//! the expected hashes.
//!
//! The expected hashes are in [`EXPECTED_HASHES`] (`expected-hashes.tsv` at the top of
//! the repository), keyed by input ID, video standard and CPU architecture. ffmpeg runs
//! its plain C code where its code for the CPU would give other results, so a build is
//! meant to be the same on every architecture, and its rows are recorded once for all
//! of them, as [`ANY_ARCH`]. Rows for one architecture, should it ever differ, take the
//! place of those for that architecture alone. They are hashes of outputs, not
//! outputs, so they hold no game data.

use std::fmt;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;

use anyhow::{Context, Result, bail};
use ld_cache::Digest;
use ld_ir::VideoStandard;
use ld_source::InputIdentity;

use crate::pipeline::{self, Options, StageHashes};
use crate::source::Source;
use crate::tools::Tools;

/// The committed table of expected hashes.
pub const EXPECTED_HASHES: &str = include_str!("../../../expected-hashes.tsv");

/// The directory under the work cache that `verify` builds in. It is emptied first.
pub const VERIFY_DIR: &str = "verify";

/// The CPU architecture of this build, as named in the table.
pub const ARCH: &str = std::env::consts::ARCH;

/// The architecture column of rows that hold on every architecture.
pub const ANY_ARCH: &str = "any";

/// One row of the table: the expected value of one hash of one stage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    pub input: String,
    pub standard: String,
    pub arch: String,
    pub stage: String,
    pub field: String,
    pub sha256: Digest,
}

impl fmt::Display for Expected {
    /// The row in the table's format.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}\t{}\t{}\t{}\t{}\t{}",
            self.input, self.standard, self.arch, self.stage, self.field, self.sha256
        )
    }
}

/// Parses the table: tab-separated input ID, standard, architecture, stage, field
/// (`cache_key` or `output_sha256`) and SHA-256, ignoring blank lines and `#` comments.
pub fn parse_table(text: &str) -> Result<Vec<Expected>> {
    let mut rows = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let [input, standard, arch, stage, field, sha256] = fields[..] else {
            bail!("line {}: expected 6 tab-separated fields", n + 1);
        };
        if !matches!(field, "cache_key" | "output_sha256") {
            bail!("line {}: unknown field {field:?}", n + 1);
        }
        let sha256 = parse_digest(sha256).with_context(|| format!("line {}", n + 1))?;
        let row = Expected {
            input: input.to_owned(),
            standard: standard.to_owned(),
            arch: arch.to_owned(),
            stage: stage.to_owned(),
            field: field.to_owned(),
            sha256,
        };
        if rows.iter().any(|r: &Expected| {
            (&r.input, &r.standard, &r.arch, &r.stage, &r.field)
                == (&row.input, &row.standard, &row.arch, &row.stage, &row.field)
        }) {
            bail!("line {}: duplicate row", n + 1);
        }
        rows.push(row);
    }
    Ok(rows)
}

fn parse_digest(hex: &str) -> Result<Digest> {
    let bytes = hex.as_bytes();
    if bytes.len() != 64 || !bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        bail!("{hex:?} is not a lower-case hex SHA-256");
    }
    let mut digest = [0; 32];
    for (byte, pair) in digest.iter_mut().zip(bytes.chunks(2)) {
        let pair = std::str::from_utf8(pair).expect("checked to be ASCII");
        *byte = u8::from_str_radix(pair, 16).expect("checked to be hex");
    }
    Ok(Digest(digest))
}

/// The rows a build's `stages` would have in the table.
pub fn rows(
    input: &str,
    standard: VideoStandard,
    arch: &str,
    stages: &[StageHashes],
) -> Vec<Expected> {
    stages
        .iter()
        .flat_map(|stage| {
            stage.fields().map(|(field, sha256)| Expected {
                input: input.to_owned(),
                standard: standard.name().to_owned(),
                arch: arch.to_owned(),
                stage: stage.stage.clone(),
                field: field.to_owned(),
                sha256,
            })
        })
        .collect()
}

/// How a stage differs from what is expected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Difference {
    pub stage: String,
    pub field: String,
    /// The expected and the built hash; `None` where one of them has no such hash.
    pub expected: Option<Digest>,
    pub built: Option<Digest>,
}

impl fmt::Display for Difference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let show = |d: Option<Digest>| d.map_or("(none)".to_owned(), |d| d.to_string());
        write!(
            f,
            "stage `{}` differs: {}\n  expected: {}\n  built:    {}",
            self.stage,
            self.field,
            show(self.expected),
            show(self.built)
        )
    }
}

/// The rows of `table` that a build of `input` for `standard` on `arch` is checked
/// against: those recorded for `arch`, or if there are none, those for [`ANY_ARCH`].
pub fn expected_rows(table: &[Expected], input: &str, standard: &str, arch: &str) -> Vec<Expected> {
    let of = |arch: &str| -> Vec<Expected> {
        table
            .iter()
            .filter(|r| r.input == input && r.standard == standard && r.arch == arch)
            .cloned()
            .collect()
    };
    let own = of(arch);
    if own.is_empty() { of(ANY_ARCH) } else { own }
}

/// The first difference, in pipeline order, between the `built` rows and the
/// `expected` ones (both of one input, standard and architecture), or `None` if they
/// are the same. Within a stage the cache key comes before the output hash: a stage
/// whose inputs or settings changed is reported by its key, one whose output changed
/// for the same key by its output.
pub fn first_difference(expected: &[Expected], built: &[Expected]) -> Option<Difference> {
    // Stages in expected order, then any stage the table does not have.
    let mut stages: Vec<&str> = Vec::new();
    for row in expected.iter().chain(built) {
        if !stages.contains(&row.stage.as_str()) {
            stages.push(&row.stage);
        }
    }
    let find = |rows: &[Expected], stage: &str, field: &str| {
        rows.iter()
            .find(|r| r.stage == stage && r.field == field)
            .map(|r| r.sha256)
    };
    for stage in stages {
        for field in ["cache_key", "output_sha256"] {
            let (e, b) = (find(expected, stage, field), find(built, stage, field));
            if e != b {
                return Some(Difference {
                    stage: stage.to_owned(),
                    field: field.to_owned(),
                    expected: e,
                    built: b,
                });
            }
        }
    }
    None
}

/// The `verify` command: builds the game for each of `standards` in a fresh work cache
/// under `work`, making the stills in `jobs` threads, and compares each stage with the
/// expected hashes. Fails if any stage differs or if there are no expected hashes for
/// the input, neither for this architecture nor for every one.
pub fn run(
    source: &Source,
    tools: &Tools,
    work: &Path,
    standards: &[VideoStandard],
    jobs: NonZeroUsize,
) -> Result<()> {
    let InputIdentity::Known(known) = &source.identity else {
        bail!(
            "cannot verify an unknown source image: expected hashes are only recorded for \
             known inputs"
        );
    };
    let table = parse_table(EXPECTED_HASHES).context("cannot read expected-hashes.tsv")?;
    let mut failed = Vec::new();
    for &standard in standards {
        let dir = work.join(VERIFY_DIR).join(standard.name());
        if dir.exists() {
            fs::remove_dir_all(&dir).with_context(|| format!("cannot remove {}", dir.display()))?;
        }
        eprintln!(
            "verify: building the game for {standard} in {}",
            dir.display()
        );
        let options = Options {
            stack: None,
            standard,
            out: dir.join("out"),
            authoring: pipeline::Authoring::Native,
            imaging: pipeline::Imaging::Native,
            jobs,
            stills_only: false,
            medium: crate::sizes::Medium::DVD5,
        };
        let build = pipeline::build(source, tools, &dir, &options)?;
        let built = rows(known.id, standard, ARCH, &build.stages);
        let expected = expected_rows(&table, known.id, standard.name(), ARCH);
        let image = build.sha256;
        if expected.is_empty() {
            eprintln!(
                "verify: no expected hashes for {} {standard}; if this build is right, add \
                 these lines to expected-hashes.tsv:",
                known.id
            );
            for row in &rows(known.id, standard, ANY_ARCH, &build.stages) {
                println!("{row}");
            }
            failed.push(standard);
            continue;
        }
        match first_difference(&expected, &built) {
            None => {
                eprintln!("verify: {standard}: every stage as expected; image SHA-256 {image}");
                fs::remove_dir_all(&dir)
                    .with_context(|| format!("cannot remove {}", dir.display()))?;
            }
            Some(difference) => {
                eprintln!("verify: {standard}: {difference}");
                eprintln!(
                    "verify: {standard}: the build is kept in {} for comparison",
                    dir.display()
                );
                println!("{standard}\t{}", difference.stage);
                failed.push(standard);
            }
        }
    }
    if !failed.is_empty() {
        let names: Vec<&str> = failed.iter().map(|s| s.name()).collect();
        bail!("verification failed for {}", names.join(", "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(byte: u8) -> Digest {
        Digest([byte; 32])
    }

    fn stages(stills_key: u8, stills_out: u8, image: u8) -> Vec<StageHashes> {
        let stage = |name: &str, key: Option<u8>, out: Option<u8>| StageHashes {
            stage: name.to_owned(),
            cache_key: key.map(digest),
            output_sha256: out.map(digest),
        };
        vec![
            stage("extract", Some(1), None),
            stage("lower", None, Some(2)),
            stage("stills", Some(stills_key), Some(stills_out)),
            stage("udf-image", Some(5), Some(image)),
        ]
    }

    fn table_rows(stills_key: u8, stills_out: u8, image: u8) -> Vec<Expected> {
        rows(
            "synthetic-test",
            VideoStandard::Pal,
            "x86_64",
            &stages(stills_key, stills_out, image),
        )
    }

    #[test]
    fn the_committed_table_parses() {
        parse_table(EXPECTED_HASHES).unwrap();
    }

    #[test]
    fn rows_round_trip_through_the_table_format() {
        let rows = table_rows(3, 4, 6);
        let text: String = rows.iter().map(|r| format!("{r}\n")).collect();
        let text = format!("# comment\n\n{text}");
        assert_eq!(parse_table(&text).unwrap(), rows);
    }

    #[test]
    fn malformed_tables_are_rejected() {
        let row = table_rows(3, 4, 6)[0].to_string();
        for bad in [
            row.replace('\t', " "),
            row.replace("cache_key", "key"),
            row.replace(&digest(1).to_string(), "01"),
            format!("{row}\n{row}"),
        ] {
            assert!(parse_table(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn identical_builds_have_no_difference() {
        assert_eq!(
            first_difference(&table_rows(3, 4, 6), &table_rows(3, 4, 6)),
            None
        );
    }

    #[test]
    fn a_changed_key_names_its_stage() {
        let difference = first_difference(&table_rows(3, 4, 6), &table_rows(9, 9, 9)).unwrap();
        assert_eq!(difference.stage, "stills");
        assert_eq!(difference.field, "cache_key");
        assert_eq!(difference.expected, Some(digest(3)));
        assert_eq!(difference.built, Some(digest(9)));
    }

    #[test]
    fn a_changed_output_under_the_same_key_names_its_stage() {
        let difference = first_difference(&table_rows(3, 4, 6), &table_rows(3, 9, 9)).unwrap();
        assert_eq!(
            (difference.stage.as_str(), difference.field.as_str()),
            ("stills", "output_sha256")
        );
    }

    #[test]
    fn rows_for_every_architecture_serve_any_without_its_own() {
        let mut table = rows(
            "synthetic-test",
            VideoStandard::Pal,
            ANY_ARCH,
            &stages(3, 4, 6),
        );
        let any = table.clone();
        assert_eq!(
            expected_rows(&table, "synthetic-test", "pal", "x86_64"),
            any
        );
        assert_eq!(
            expected_rows(&table, "synthetic-test", "pal", "aarch64"),
            any
        );
        assert!(expected_rows(&table, "synthetic-test", "ntsc", "aarch64").is_empty());
        assert!(expected_rows(&table, "other", "pal", "aarch64").is_empty());
        // An architecture's own rows take the place of the shared ones, for it alone.
        let own = table_rows(3, 9, 9);
        table.extend(own.clone());
        assert_eq!(
            expected_rows(&table, "synthetic-test", "pal", "x86_64"),
            own
        );
        assert_eq!(
            expected_rows(&table, "synthetic-test", "pal", "aarch64"),
            any
        );
    }

    #[test]
    fn a_missing_stage_is_a_difference() {
        let mut built = table_rows(3, 4, 6);
        built.retain(|r| r.stage != "lower");
        let difference = first_difference(&table_rows(3, 4, 6), &built).unwrap();
        assert_eq!(difference.stage, "lower");
        assert_eq!(difference.built, None);
    }
}
