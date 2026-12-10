//! The save codes of Myst Island's lowering with state, from the archive extracted from
//! the real source disc: prints the layout and checks that every checkpoint state of
//! the pages, the hand, the ending, the ship, the gears, the pilot light and the
//! rocket's power comes back from its code, the power with the generator set to give it
//! and the ship afloat with the courtyard boxes open that raise it.
//! The archive is not in the repository, so the test is ignored by default; run it
//! with `cargo test -p ld-compile --test real_savecode -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::savecode::SaveCodes;
use ld_ir::{Life, SceneId, VariableId};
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

/// The generator's buttons that give the rocket the right power, the first such
/// combination counting the buttons as bits.
const POWERING: u16 = 0b1011_1110;
/// The courtyard boxes open that raise the ship, a bit each of boxes 26 to 33.
const BOXES_RAISING: u16 = 0b0011_0010;

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn myst_island_checkpoints_round_trip() {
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
    disc.validate().unwrap();
    let codes = SaveCodes::new(&disc)
        .unwrap()
        .expect("Myst Island has checkpoints");
    let progress: Vec<VariableId> = disc
        .variables
        .iter()
        .filter(|v| v.life == Life::Progress)
        .map(|v| v.id)
        .collect();
    println!(
        "checkpoints {:?}; progress variables {:?}",
        codes.scenes(),
        progress.iter().map(|v| v.0).collect::<Vec<_>>()
    );
    println!(
        "{} payload bits, {} symbols; fields {:?}",
        codes.payload_bits(),
        codes.len(),
        codes.slots()
    );
    let library = SceneId(4329 << 16 | 4396);
    assert_eq!(codes.scenes(), [library]);
    assert_eq!(codes.len(), 6);

    let id = |n: u32| VariableId(n);
    let mut checked = 0;
    for red in 0u16..32 {
        for blue in 0u16..32 {
            for held in 0u16..14 {
                for ending in [0u16, 3, 4] {
                    let (red, blue) = if ending == 4 { (31, 31) } else { (red, blue) };
                    let book = |pages: u16| {
                        pages | if pages == 31 { 64 } else { 0 } | if ending == 4 { 32 } else { 0 }
                    };
                    let flags = (red + blue + held) % 16;
                    let values = BTreeMap::from([
                        (id(10), flags & 1),
                        (id(40), flags >> 1 & 1),
                        (id(98), flags >> 2 & 1),
                        (id(1132), flags >> 3),
                        (id(106), ending),
                        (id(1000), held),
                        (id(1001), book(red)),
                        (id(1002), book(blue)),
                    ]);
                    let code = codes.encode(library, &values).unwrap();
                    let loaded = codes.decode(&code).unwrap();
                    for (v, value) in &values {
                        assert_eq!(loaded.values[v], *value, "{v} in {code}");
                    }
                    // The rest of the game at its start, but for the generator, which
                    // a code with the rocket powered puts on buttons that power it, and
                    // the courtyard boxes, which one with the ship afloat opens.
                    let powered = flags >> 3 == 1;
                    let afloat = flags & 1 == 1;
                    for v in &disc.variables {
                        let expected = match v.id.0 {
                            1119 if powered => POWERING,
                            1131 if powered => 59,
                            1107 if afloat => BOXES_RAISING,
                            _ => v.initial,
                        };
                        if v.life != Life::Progress {
                            assert_eq!(loaded.values[&v.id], expected, "{}", v.id);
                        }
                    }
                    checked += 1;
                }
            }
        }
    }
    println!("{checked} states round-trip");
}
