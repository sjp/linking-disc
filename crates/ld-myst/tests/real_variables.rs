//! Indexes the variables of every archive extracted from the real source disc and prints,
//! per archive, the number of variables, reads and writes and the read-only, write-only
//! and other-only lists. The archives are not in the repository, so the test is ignored
//! by default; run it with
//! `cargo test -p ld-myst --test real_variables -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::Archive;
use ld_myst::{Stack, VariableIndex};

/// The age archives, by file name without `.dat`.
const AGES: [&str; 6] = ["myst", "channel", "mechan", "selen", "stone", "dunny"];

/// The extract stage output's `files/` directory under `work/` that has every age.
fn files() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files"))
        .find(|d| AGES.iter().all(|a| d.join(format!("{a}.dat")).is_file()))
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn variables_of_every_age() {
    let Some(dir) = files() else {
        eprintln!("skipped: no extracted archives under work/extract");
        return;
    };
    for age in AGES {
        let path = dir.join(format!("{age}.dat"));
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let stack = Stack::read(age, &mut archive).unwrap();
        let index = VariableIndex::build(&stack);

        println!(
            "{age}: {} variables, {} uses: {} reads, {} writes, {} other",
            index.uses.len(),
            index.uses.values().map(Vec::len).sum::<usize>(),
            index.reads(),
            index.writes(),
            index.others()
        );
        println!(
            "  read only ({}): {:?}",
            index.read_only().len(),
            index.read_only()
        );
        println!(
            "  write only ({}): {:?}",
            index.write_only().len(),
            index.write_only()
        );
        println!(
            "  other only ({}): {:?}",
            index.other_only().len(),
            index.other_only()
        );

        assert!(!index.uses.is_empty(), "{age} names no variable");
        assert_eq!(
            index.uses.values().map(Vec::len).sum::<usize>(),
            index.reads() + index.writes() + index.others()
        );
    }
}
