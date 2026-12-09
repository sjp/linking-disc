//! Packs the state of Myst Island's lowering with state, from the archive extracted from
//! the real source disc, into the registers, and prints how full they are. The archive
//! is not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-compile --test real_registers -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::{Gprms, Limits, allocate};
use ld_ir::Life;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};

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
fn myst_island_state_fits_the_registers() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let disc = lower_stack_with_state(&stack, &graph, &mut archive)
        .unwrap()
        .disc;

    let count = |f: fn(&Life) -> bool| disc.variables.iter().filter(|v| f(&v.life)).count();
    println!(
        "variables: {} progress, {} game, {} local",
        count(|l| *l == Life::Progress),
        count(|l| *l == Life::Game),
        count(|l| matches!(l, Life::Local(_)))
    );
    let a = allocate(&disc, &Limits::DVDAUTHOR).unwrap();
    println!("dvdauthor: {}", a.summary());
    let sharing = a
        .fields
        .iter()
        .filter(|(id, f)| {
            a.fields
                .iter()
                .any(|(other, g)| other != *id && f.gprm == g.gprm && f.mask() & g.mask() != 0)
        })
        .count();
    println!("variables sharing bits with another: {sharing}");
    let free = Limits {
        reserved_gprms: Gprms::NONE,
        ..Limits::DVDAUTHOR
    };
    println!(
        "no backend registers: {}",
        allocate(&disc, &free).unwrap().summary()
    );
}
