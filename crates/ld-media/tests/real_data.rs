//! Probes the movies extracted from the real source disc. They are not in the
//! repository, so this test is ignored by default; run it with
//! `cargo test -p ld-media --test real_data -- --ignored --nocapture` after
//! `linking-disc extract --source <image>` has filled `work/`.

use std::path::{Path, PathBuf};

use ld_cache::fs::sorted_dir_entries;
use ld_cache::{ExternalTool, ToolPin};
use ld_media::{FrameRate, StreamKind, probe};

/// Every `.mov` file under `dir`, recursively, in sorted order.
fn movies_in(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = sorted_dir_entries(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            movies_in(&path, out);
        } else if path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mov"))
        {
            out.push(path);
        }
    }
}

/// The movies of every extract stage output under `work/`.
fn movies() -> Vec<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    let Ok(keys) = sorted_dir_entries(&extract) else {
        eprintln!("skipped: {} not found", extract.display());
        return Vec::new();
    };
    let mut paths = Vec::new();
    for key in keys {
        movies_in(&key.path().join("files"), &mut paths);
    }
    if paths.is_empty() {
        eprintln!("skipped: no extracted movies in {}", extract.display());
    }
    paths
}

fn summary(info: &ld_media::MovieInfo) -> String {
    let streams: Vec<String> = info
        .streams
        .iter()
        .map(|s| {
            let codec = s.codec.as_deref().unwrap_or("?");
            let frames = s.frame_count.map_or("?".into(), |n| n.to_string());
            match &s.kind {
                StreamKind::Video(v) => {
                    let rate = match v.frame_rate {
                        FrameRate::Constant(r) => format!("{r}"),
                        FrameRate::Variable { base, average } => format!("{base} (avg {average})"),
                        FrameRate::Unknown { .. } => "?".into(),
                    };
                    let size = |n: Option<u32>| n.map_or("?".into(), |n| n.to_string());
                    format!(
                        "{codec} {}x{} {} {rate} fps {frames} frames",
                        size(v.width),
                        size(v.height),
                        v.pixel_format.as_deref().unwrap_or("?")
                    )
                }
                StreamKind::Audio(a) => format!(
                    "{codec} {} Hz {} ch {}",
                    a.sample_rate.map_or("?".into(), |n| n.to_string()),
                    a.channels.map_or("?".into(), |n| n.to_string()),
                    a.sample_format.as_deref().unwrap_or("?")
                ),
                StreamKind::Other(kind) => format!("{kind} {codec}"),
            }
        })
        .collect();
    let duration = info.duration.map_or("?".into(), |d| {
        format!("{}.{:06}s", d.as_secs(), d.subsec_micros())
    });
    format!("{duration}: {}", streams.join(", "))
}

#[test]
#[ignore = "needs movies extracted from the real source disc in work/"]
fn probes_every_extracted_movie() {
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tool up like the CLI does; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    let ffprobe = ExternalTool::find(ToolPin::pinned("ffprobe").unwrap(), &search_path)
        .and_then(|tool| tool.check(false))
        .unwrap_or_else(|e| panic!("{e}"));

    let movies = movies();
    let mut failures = Vec::new();
    for path in &movies {
        match probe(&ffprobe, path) {
            Ok(info) => eprintln!("{}: {}", path.display(), summary(&info)),
            Err(e) => failures.push(e.to_string()),
        }
    }
    eprintln!("probed {} movies", movies.len());
    assert!(
        failures.is_empty(),
        "{} of {} movies failed:\n{}",
        failures.len(),
        movies.len(),
        failures.join("\n")
    );
}
