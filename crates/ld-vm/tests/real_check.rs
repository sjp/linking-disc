//! Compiles Myst Island, from the archive extracted from the real source disc, for both
//! standards and checks that every menu and button can be reached. The archive is not in
//! the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_check -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::{AdjacencyOverrides, Limits, compile};
use ld_ir::VideoStandard;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack, start_card};
use ld_vm::{Options, check};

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
fn every_myst_island_menu_and_button_is_reachable() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let disc = lower_stack(&stack, &graph, &mut archive).unwrap().disc;

    for standard in VideoStandard::ALL {
        let program = compile(
            &disc,
            &AdjacencyOverrides::default(),
            standard,
            &Limits::DVDAUTHOR,
        )
        .unwrap();
        let report = check(&program, &Options::default());
        for finding in &report.findings {
            println!("{standard}: {finding}");
        }
        assert!(report.passed());
        assert_eq!(report.paths.len(), program.menus().count());
        let longest = report.paths.iter().map(|p| p.keys.len()).max().unwrap();
        let total: usize = report.paths.iter().map(|p| p.keys.len()).sum();
        println!(
            "{standard}: {} menus reachable, longest shortest path {longest} keys, \
             mean {:.1} keys",
            report.paths.len(),
            total as f64 / report.paths.len() as f64
        );
    }
}
