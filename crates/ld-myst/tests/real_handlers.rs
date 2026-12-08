//! Indexes the age handler calls of every archive extracted from the real source disc and
//! prints, per archive, the number of handlers and calls, by place. The archives are not
//! in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-myst --test real_handlers -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::Archive;
use ld_myst::{CallPlace, HandlerIndex, ScriptPlace, Stack};

/// The archives that call handlers, by file name without `.dat`.
const ARCHIVES: [&str; 8] = [
    "myst", "channel", "mechan", "selen", "stone", "dunny", "intro", "credits",
];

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

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn handlers_of_every_archive() {
    let Some(dir) = files() else {
        eprintln!("skipped: no extracted archives under work/extract");
        return;
    };
    for name in ARCHIVES {
        let path = dir.join(format!("{name}.dat"));
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let index = HandlerIndex::build(&Stack::read(name, &mut archive).unwrap());

        let calls = index.calls.values().flatten();
        let (mut hotspot, mut init, mut exit, mut control, mut hover) = (0, 0, 0, 0, 0);
        for call in calls {
            match call.place {
                CallPlace::Script { script, .. } => match script {
                    ScriptPlace::Hotspot { .. } => hotspot += 1,
                    ScriptPlace::Init => init += 1,
                    ScriptPlace::Exit => exit += 1,
                },
                CallPlace::Control { .. } => control += 1,
                CallPlace::Hover { .. } => hover += 1,
            }
        }
        println!(
            "{name}: {} handlers, {} calls: {hotspot} hotspot scripts, {init} INIT, \
             {exit} EXIT, {control} control, {hover} hover",
            index.calls.len(),
            index.len()
        );
        assert!(!index.is_empty(), "{name} calls no handler");
        assert_eq!(index.len(), hotspot + init + exit + control + hover);
    }
}
