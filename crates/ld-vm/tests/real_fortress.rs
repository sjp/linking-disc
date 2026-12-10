//! Mechanical's fortress rotation, from the archive extracted from the real source disc,
//! lowered with state, compiled and played by `ld-vm`: the simulator on the island,
//! which in the game runs the fortress's levers on a hologram and keeps nothing, shows
//! no button for its levers and leaves the fortress's direction as it was. The keys
//! are found by walking and by the buttons' hotspots, not written down. The archive is
//! not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_fortress -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};

/// `mechan.dat` from the first extract stage output under `work/` that has one.
fn mechan_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/mechan.dat"))
        .find(|p| p.is_file())
}

/// Where Mechanical's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 2 << 16;

/// The fortress's direction.
const DIRECTION: u16 = 5;

/// The simulator and its two levers.
const SIMULATOR: u16 = 6044;
const SIMULATOR_LEVERS: [u32; 2] = [2, 4];

/// Mechanical lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = mechan_archive() else {
        eprintln!("skipped: no extracted mechan.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("mechan", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("mechan").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Some(Player::new(lowering.disc, &Limits::NATIVE))
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_simulator_keeps_nothing() {
    let Some(mut p) = player() else { return };
    p.walk_to(SceneId(SIMULATOR.into()));
    for lever in SIMULATOR_LEVERS {
        assert!(!p.shows(lever), "lever {lever}");
    }
    assert_eq!(p.value(AGE | u32::from(DIRECTION)), 0);
    p.replays();
}
