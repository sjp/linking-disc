//! Encodes every still of Myst Island, from the archive extracted from the real source
//! disc, for both standards, and prints the sizes. The archive is not in the repository,
//! so the test is ignored by default; run it with
//! `cargo test -p ld-media --release --test real_stills -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.
//!
//! The encoded stills go to a cache in the system's temporary directory, which is
//! removed at the end.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_cache::{Cache, ExternalTool, ToolPin};
use ld_ir::VideoStandard;
use ld_media::{QUANTISER, encode_still};
use ld_mohawk::{Archive, decode_image};
use ld_myst::{NavGraph, Stack, lower_stack, start_card};

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_myst_island_still_encodes() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    #[allow(
        clippy::disallowed_methods,
        reason = "the test looks the tool up like the CLI does; nothing reaches an output"
    )]
    let search_path = std::env::var_os("PATH").unwrap_or_default();
    let ffmpeg = ExternalTool::find(ToolPin::pinned("ffmpeg").unwrap(), &search_path)
        .and_then(|tool| tool.check(false))
        .unwrap_or_else(|e| panic!("{e}"));

    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack(&stack, &graph, &mut archive).unwrap();
    let images: Vec<_> = lowering
        .stills
        .values()
        .map(|image| decode_image(&archive.read(image.base.tag, image.base.id).unwrap()).unwrap())
        .collect();

    let root = std::env::temp_dir().join(format!("ld-media-real-stills-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let cache = Cache::new(&root);
    println!("stills: {}, quantiser {QUANTISER}", images.len());
    for standard in VideoStandard::ALL {
        let sizes: Vec<u64> = images
            .iter()
            .map(|image| {
                encode_still(&cache, &ffmpeg, image, standard)
                    .unwrap()
                    .bytes
            })
            .collect();
        let total: u64 = sizes.iter().sum();
        println!(
            "{standard}: total {total} bytes, average {} bytes, min {}, max {}",
            total / sizes.len() as u64,
            sizes.iter().min().unwrap(),
            sizes.iter().max().unwrap(),
        );
    }
    fs::remove_dir_all(&root).unwrap();
}
