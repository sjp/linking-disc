//! Lays out every scene of Myst Island, from the archive extracted from the real source
//! disc, and prints how many links it took. The archive is not in the repository, so
//! the test is ignored by default; run it with
//! `cargo test -p ld-compile --test real_layout -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::{AdjacencyOverrides, Direction, layout_disc};
use ld_ir::ButtonHint;
use ld_mohawk::Archive;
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
fn every_myst_island_scene_is_laid_out() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let disc = lower_stack(&stack, &graph, &mut archive).unwrap().disc;

    let layouts = layout_disc(&disc, &AdjacencyOverrides::default()).unwrap();
    let mut links = 0;
    let mut forward_defaults = 0;
    for scene in &disc.scenes {
        let a = &layouts[&scene.id];
        assert!(a.is_strongly_connected(), "{}", scene.id);
        links += a
            .links
            .keys()
            .flat_map(|&b| Direction::ALL.map(|d| a.neighbour(b, d)))
            .flatten()
            .count();
        let default = scene.buttons.iter().find(|b| b.id == a.default).unwrap();
        forward_defaults += usize::from(default.hint == ButtonHint::Forward);
    }
    let buttons: usize = disc.scenes.iter().map(|s| s.buttons.len()).sum();
    println!(
        "scenes: {}, buttons: {buttons}, links: {links}, forward defaults: {forward_defaults}",
        disc.scenes.len()
    );
}
