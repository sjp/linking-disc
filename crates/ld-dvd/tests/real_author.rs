//! Authors Myst Island, from the archive extracted from the real source disc, for both
//! standards, and authors it a second time in another work cache to check that the
//! `VIDEO_TS` bytes are the same and that the highlight areas in the NAV packs are the
//! button rectangles. The archive is not in the repository, so the test is ignored by
//! default; run it with
//! `cargo test -p ld-dvd --release --test real_author -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.
//!
//! Everything goes to caches in the system's temporary directory, which are removed at
//! the end.

mod common;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::PathBuf;

use common::{menu_rects, nav_buttons, tool};
use ld_cache::Cache;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::{AdjacencyOverrides, Limits, compile};
use ld_dvd::{Backend, DiscMedia, DvdauthorBackend, DvdauthorTools};
use ld_ir::{MediaKind, MediaRef, VideoStandard};
use ld_media::encode_still;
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
fn myst_island_authors_the_same_twice_for_both_standards() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let (Some(ffmpeg), Some(spumux), Some(dvdauthor)) =
        (tool("ffmpeg"), tool("spumux"), tool("dvdauthor"))
    else {
        return;
    };
    let tools = DvdauthorTools {
        ffmpeg: ffmpeg.clone(),
        spumux,
        dvdauthor,
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack(&stack, &graph, &mut archive).unwrap();
    let images: Vec<_> = lowering
        .stills
        .iter()
        .map(|(hash, image)| {
            let still = MediaRef {
                hash: *hash,
                kind: MediaKind::Still,
            };
            assert!(image.layers.is_empty());
            let decoded =
                decode_image(&archive.read(image.base.tag, image.base.id).unwrap()).unwrap();
            (still, decoded)
        })
        .collect();

    for standard in VideoStandard::ALL {
        let program = compile(
            &lowering.disc,
            &AdjacencyOverrides::default(),
            standard,
            &Limits::DVDAUTHOR,
        )
        .unwrap();
        let mut built = Vec::new();
        for run in ["a", "b"] {
            let root = std::env::temp_dir().join(format!(
                "ld-dvd-real-author-{standard}-{run}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&root);
            let cache = Cache::new(&root);
            let stills: BTreeMap<_, _> = images
                .iter()
                .map(|(still, image)| {
                    let encoded = encode_still(&cache, &ffmpeg, image, standard).unwrap();
                    (*still, encoded.path)
                })
                .collect();
            let media = DiscMedia::new(&lowering.disc, stills);
            let backend = DvdauthorBackend::new(cache, tools.clone(), 0);
            let video_ts = backend.author(&program, &media).unwrap();
            let files: BTreeMap<String, Vec<u8>> = sorted_dir_entries(&video_ts.dir)
                .unwrap()
                .iter()
                .map(|e| {
                    let name = e.file_name().into_string().unwrap();
                    (name, fs::read(e.path()).unwrap())
                })
                .collect();
            built.push(files);
            fs::remove_dir_all(&root).unwrap();
        }
        let sizes: Vec<String> = built[0]
            .iter()
            .map(|(name, bytes)| format!("{name} {}", bytes.len()))
            .collect();
        let total: usize = built[0].values().map(Vec::len).sum();
        println!("{standard}: {total} bytes: {}", sizes.join(", "));
        assert!(built[0] == built[1], "{standard}: the two builds differ");

        // Every highlight area is its button's rectangle exactly, with inclusive ends
        // inside the frame.
        let frame = standard.frame_size();
        for t in 1..=program.titlesets.len() {
            let nav = nav_buttons(&built[0][&format!("VTS_{t:02}_0.VOB")]);
            assert_eq!(nav, menu_rects(&program, t), "{standard}: titleset {t}");
            for [_, x_end, _, y_end] in nav.iter().flatten() {
                assert!(*x_end < frame.width && *y_end < frame.height, "{standard}");
            }
        }
    }
}
