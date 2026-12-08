//! Builds the navigation graph of Myst Island from the archive extracted from the real
//! source disc and prints its size. The archive is not in the repository, so the test is
//! ignored by default; run it with
//! `cargo test -p ld-myst --test real_nav -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, start_card};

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
fn myst_island_navigation_graph() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let start = start_card("myst").unwrap();
    let graph = NavGraph::build(&stack, start).unwrap();

    println!("cards: {}", graph.cards.len());
    println!("hotspots: {}", graph.hotspots.len());
    println!("edges: {}", graph.edges.len());
    println!(
        "conditional edges: {}",
        graph.edges.iter().filter(|e| e.conditional).count()
    );
    println!("reachable from {start}: {}", graph.reachable.len());
    println!("unreachable: {}", graph.unreachable().len());
    for (class, count) in graph.class_counts() {
        println!("{}: {count}", class.name());
    }

    assert_eq!(graph.cards.len(), 309);
    assert_eq!(
        graph.hotspots.len(),
        graph.class_counts().values().sum::<usize>()
    );
    assert!(graph.reachable.len() > 1);
}
