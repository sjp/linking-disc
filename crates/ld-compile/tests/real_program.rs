//! Compiles Myst Island, from the archive extracted from the real source disc, into its
//! menu program for both standards and prints how it is split. The archive is not in the
//! repository, so the test is ignored by default; run it with
//! `cargo test -p ld-compile --test real_program -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::{AdjacencyOverrides, Command, Limits, compile};
use ld_ir::VideoStandard;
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
fn myst_island_compiles_for_both_standards() {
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
        let sizes: Vec<usize> = program.titlesets.iter().map(|t| t.menus.len()).collect();
        let mut buttons = 0;
        let mut crossing = 0;
        for (at, menu) in program.menus() {
            for b in &menu.buttons {
                let Command::JumpMenu(to) = b.command;
                assert!(program.menu(to).is_some());
                buttons += 1;
                crossing += usize::from(to.titleset != at.titleset);
            }
        }
        println!(
            "{standard}: menus per titleset {sizes:?}, buttons {buttons}, \
             jumps to another titleset {crossing}"
        );
    }
}
