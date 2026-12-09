//! Checks the variable catalogue against the variable index of every archive extracted
//! from the real source disc: every variable the data names has an entry, and every read
//! that picks from two or more things has room for every value the entry gives. Prints
//! the bits each table needs. The archives are not in the repository, so the test is
//! ignored by default; run it with
//! `cargo test -p ld-myst --test real_catalogue -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::Archive;
use ld_myst::{Access, Bits, GLOBAL, Kind, Stack, VariableIndex, catalogue, lookup};

/// The archives that name variables, by file name without `.dat`.
const ARCHIVES: [&str; 8] = [
    "myst", "channel", "mechan", "selen", "stone", "dunny", "intro", "credits",
];

/// The card scratch variable, which each card uses with its own range.
const SCRATCH: u16 = 105;

/// The extract stage output's `files/` directory under `work/` that has every archive.
fn files() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files"))
        .find(|d| {
            ARCHIVES
                .iter()
                .all(|a| d.join(format!("{a}.dat")).is_file())
        })
}

fn print_bits(name: &str, bits: Bits) {
    println!(
        "{name}: {} bits: {} progress, {} age, {} visit, {} card",
        bits.total(),
        bits.progress,
        bits.age,
        bits.visit,
        bits.card
    );
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn catalogue_covers_every_variable() {
    let Some(dir) = files() else {
        eprintln!("skipped: no extracted archives under work/extract");
        return;
    };
    let mut missing = Vec::new();
    let mut narrow = Vec::new();
    for age in ARCHIVES {
        let path = dir.join(format!("{age}.dat"));
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let stack = Stack::read(age, &mut archive).unwrap();
        let index = VariableIndex::build(&stack);
        for (&number, uses) in &index.uses {
            let Some(entry) = lookup(age, number) else {
                missing.push((age, number));
                continue;
            };
            if number == SCRATCH || !matches!(entry.kind, Kind::Stored(_) | Kind::Computed) {
                continue;
            }
            for u in uses {
                if let Access::Read { branches } = u.access
                    && branches >= 2
                    && branches < usize::from(entry.values)
                {
                    narrow.push((age, number, u.card, branches, entry.values));
                }
            }
        }
        print_bits(age, Bits::of(catalogue(age).unwrap()));
    }
    print_bits("global", Bits::of(GLOBAL));
    assert!(missing.is_empty(), "no catalogue entry: {missing:?}");
    assert!(
        narrow.is_empty(),
        "reads with fewer branches than values: {narrow:?}"
    );
}
