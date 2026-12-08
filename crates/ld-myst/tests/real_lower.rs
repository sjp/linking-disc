//! Lowers Myst Island from the archive extracted from the real source disc to the IR
//! and prints the lowering report. The archive is not in the repository, so the test is
//! ignored by default; run it with
//! `cargo test -p ld-myst --test real_lower -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::Archive;
use ld_myst::{MAX_BUTTONS, NavGraph, Stack, lower_stack, start_card};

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
fn myst_island_lowers_to_a_valid_disc() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack(&stack, &graph, &mut archive).unwrap();

    print!("{}", lowering.report.to_json().to_pretty_string());
    println!("distinct stills: {}", lowering.stills.len());
    let mut sizes: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for scene in &lowering.disc.scenes {
        *sizes
            .entry((scene.source_size.width, scene.source_size.height))
            .or_default() += 1;
    }
    println!("still sizes: {sizes:?}");
    let mut hints: BTreeMap<String, usize> = BTreeMap::new();
    for button in lowering.disc.scenes.iter().flat_map(|s| &s.buttons) {
        *hints.entry(format!("{:?}", button.hint)).or_default() += 1;
    }
    println!("button hints: {hints:?}");

    let report = &lowering.report;
    assert_eq!(
        report.scenes + report.dead_ends.len(),
        graph.reachable.len()
    );
    assert!(lowering.report.max_buttons <= MAX_BUTTONS);
    if let Err(invalid) = lowering.disc.validate() {
        panic!("{invalid}");
    }
}
