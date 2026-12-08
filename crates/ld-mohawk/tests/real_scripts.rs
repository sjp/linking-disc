//! Decodes every card script (`INIT` and `EXIT`) and every hotspot payload (`RLST`) of
//! the archives extracted from the real source disc, and prints an opcode histogram per
//! archive. The archives are not in the repository, so these tests are ignored by
//! default; run them with
//! `cargo test -p ld-mohawk --test real_scripts -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::{Archive, CardTarget, HotspotList, Opcode, Script, ScriptKind, Tag};
use ld_testkit::CardScriptBuilder;

const INIT: Tag = Tag(*b"INIT");
const EXIT: Tag = Tag(*b"EXIT");
const RLST: Tag = Tag(*b"RLST");
const VIEW: Tag = Tag(*b"VIEW");

/// Card scripts on the known disc.
const INITS: usize = 166;
const EXITS: usize = 36;

/// The `.dat` files of the extract stage outputs under `work/`, one per file name.
fn archives() -> Vec<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    let Ok(keys) = sorted_dir_entries(&extract) else {
        eprintln!("skipped: {} not found", extract.display());
        return Vec::new();
    };
    let mut paths = Vec::new();
    for key in keys {
        let Ok(files) = sorted_dir_entries(&key.path().join("files")) else {
            continue;
        };
        paths.extend(
            files
                .iter()
                .map(|f| f.path())
                .filter(|p| p.extension().is_some_and(|e| e == "dat")),
        );
    }
    let mut seen = BTreeSet::new();
    paths.retain(|p| seen.insert(p.file_name().map(ToOwned::to_owned)));
    if paths.is_empty() {
        eprintln!("skipped: no extracted archives in {}", extract.display());
    }
    paths
}

/// Writes a decoded card script back with the test-kit writer.
fn rebuild(script: &Script) -> Vec<u8> {
    let mut b = CardScriptBuilder::new();
    for e in &script.entries {
        b = b.entry(
            e.target.unwrap_or_default(),
            e.opcode.code(),
            e.var,
            &e.args,
            e.tail,
        );
    }
    b.trailing(&script.trailing).build()
}

/// The histogram key of an opcode: its code, then its name if it has one.
fn name(opcode: Opcode) -> String {
    match opcode {
        Opcode::Unknown(c) => format!("{c:3} unknown"),
        Opcode::Handler(c) => format!("{c:3} handler"),
        named => format!("{:3} {named:?}", named.code()),
    }
}

/// Where scripts were found, for the histogram columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Hotspot,
    Init,
    Exit,
}

#[test]
#[ignore = "needs archives extracted from the real source disc in work/"]
fn decodes_every_script() {
    let mut failures = Vec::new();
    let mut counts: BTreeMap<Place, usize> = BTreeMap::new();
    let mut other: BTreeMap<String, usize> = BTreeMap::new();
    let mut unknown: BTreeSet<u16> = BTreeSet::new();

    for path in archives() {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let cards: BTreeSet<u16> = archive.resources(VIEW).iter().map(|r| r.id()).collect();
        let mut histogram: BTreeMap<String, BTreeMap<Place, usize>> = BTreeMap::new();
        let mut scripts: Vec<(Place, String, Script)> = Vec::new();

        for (tag, kind, place) in [
            (INIT, ScriptKind::Init, Place::Init),
            (EXIT, ScriptKind::Exit, Place::Exit),
        ] {
            for id in archive
                .resources(tag)
                .iter()
                .map(|r| r.id())
                .collect::<Vec<_>>()
            {
                let name = format!("{file} {tag} {id}");
                let data = archive.read(tag, id).unwrap();
                match Script::parse(&data, kind) {
                    Ok(script) => {
                        if rebuild(&script) != data {
                            failures.push(format!("{name}: does not rebuild to the same bytes"));
                        }
                        if !script.trailing.is_empty() {
                            *other
                                .entry(format!("{tag} with trailing {:?}", script.trailing))
                                .or_default() += 1;
                        }
                        scripts.push((place, name, script));
                    }
                    Err(e) => failures.push(format!("{name}: {e}")),
                }
            }
        }

        for id in archive
            .resources(RLST)
            .iter()
            .map(|r| r.id())
            .collect::<Vec<_>>()
        {
            let list = HotspotList::parse(&archive.read(RLST, id).unwrap()).unwrap();
            for h in &list.hotspots {
                let name = format!("{file} {RLST} {id} hotspot {}", h.index);
                match h.action() {
                    Ok(action) => scripts.extend(
                        action
                            .scripts()
                            .into_iter()
                            .map(|s| (Place::Hotspot, name.clone(), s.clone())),
                    ),
                    Err(e) => failures.push(format!("{name}: {e}")),
                }
            }
        }

        for (place, name, script) in &scripts {
            *counts.entry(*place).or_default() += 1;
            for e in &script.entries {
                *histogram
                    .entry(self::name(e.opcode))
                    .or_default()
                    .entry(*place)
                    .or_default() += 1;
                if let Opcode::Unknown(c) = e.opcode {
                    unknown.insert(c);
                }
                if let Some(change) = e.card_change() {
                    let card = match change.target {
                        CardTarget::Card(c) | CardTarget::DestinationOr { card: c, .. } => c,
                        CardTarget::Destination | CardTarget::Remembered => continue,
                    };
                    if !cards.contains(&card) {
                        failures.push(format!("{name}: {:?} to no card {card}", e.opcode));
                    }
                }
            }
        }

        eprintln!("{file} opcodes (hotspot, INIT, EXIT):");
        for (op, places) in &histogram {
            let n = |p| places.get(&p).copied().unwrap_or(0);
            eprintln!(
                "  {op}: {}, {}, {}",
                n(Place::Hotspot),
                n(Place::Init),
                n(Place::Exit)
            );
        }
    }

    eprintln!("scripts: {counts:?}");
    eprintln!("unknown opcodes below 100: {unknown:?}");
    for (key, n) in &other {
        eprintln!("{key}: {n}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    if !counts.is_empty() {
        assert_eq!(counts.get(&Place::Init), Some(&INITS));
        assert_eq!(counts.get(&Place::Exit), Some(&EXITS));
    }
}
