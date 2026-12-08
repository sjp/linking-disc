//! Parses every hotspot list (`RLST`), cursor list (`HINT`) and cursor hot point
//! (`CLRC`) of the archives extracted from the real source disc. The archives are not in
//! the repository, so these tests are ignored by default; run them with
//! `cargo test -p ld-mohawk --test real_hotspots -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::{Archive, Cursor, CursorChoice, CursorList, HotPoint, HotspotList, Tag};
use ld_testkit::{CursorListBuilder, HotspotListBuilder};

const RLST: Tag = Tag(*b"RLST");
const HINT: Tag = Tag(*b"HINT");
const CLRC: Tag = Tag(*b"CLRC");
const VIEW: Tag = Tag(*b"VIEW");
const WDIB: Tag = Tag(*b"WDIB");

/// The DVD-Video limit on buttons per menu.
const DVD_BUTTONS: usize = 36;

/// Hotspot lists on the known disc.
const LISTS: usize = 1331;
/// Cards on the known disc with more hotspots than [`DVD_BUTTONS`].
const OVER_DVD_LIMIT: usize = 3;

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

/// Writes a parsed hotspot list back with the test-kit writer.
fn rebuild(list: &HotspotList) -> Vec<u8> {
    let mut b = HotspotListBuilder::new();
    for h in &list.hotspots {
        let r = h.rect;
        b = b.hotspot(
            h.kind,
            h.flags,
            [r.left, r.top, r.right, r.bottom],
            h.destination,
            &h.payload,
        );
    }
    b.trailing(&list.trailing).build()
}

/// Writes a parsed cursor list back with the test-kit writer.
fn rebuild_cursors(list: &CursorList) -> Vec<u8> {
    let mut b = CursorListBuilder::new();
    for e in &list.entries {
        b = match &e.cursor {
            CursorChoice::Fixed(c) => b.cursor(e.hotspot, c.id()),
            CursorChoice::Conditional { variable, cursors } => {
                let ids: Vec<u16> = cursors.iter().map(|c| c.id()).collect();
                b.conditional(e.hotspot, *variable, &ids)
            }
        };
    }
    b.trailing(&list.trailing).build()
}

fn cursor_name(cursor: Cursor) -> String {
    match cursor {
        Cursor::Other(id) => format!("other {id}"),
        named => format!("{named:?}"),
    }
}

fn print(title: &str, stats: &BTreeMap<String, usize>) {
    eprintln!("{title}:");
    for (key, n) in stats {
        eprintln!("  {key}: {n}");
    }
}

#[test]
#[ignore = "needs archives extracted from the real source disc in work/"]
fn parses_every_hotspot_list() {
    let mut failures = Vec::new();
    let mut lists = 0usize;
    let mut per_card: BTreeMap<usize, usize> = BTreeMap::new();
    let mut over_limit = Vec::new();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    let mut cursors: BTreeMap<String, usize> = BTreeMap::new();
    let mut other: BTreeMap<String, usize> = BTreeMap::new();
    let count = |map: &mut BTreeMap<String, usize>, key: String| {
        *map.entry(key).or_default() += 1;
    };

    for path in archives() {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let cards: BTreeSet<u16> = archive.resources(VIEW).iter().map(|r| r.id()).collect();
        let images: BTreeSet<u16> = archive.resources(WDIB).iter().map(|r| r.id()).collect();
        let mut sizes = BTreeMap::new();

        for id in archive
            .resources(RLST)
            .iter()
            .map(|r| r.id())
            .collect::<Vec<_>>()
        {
            let name = format!("{file} {RLST} {id}");
            let data = archive.read(RLST, id).unwrap();
            let list = match HotspotList::parse(&data) {
                Ok(list) => list,
                Err(e) => {
                    failures.push(format!("{name}: {e}"));
                    continue;
                }
            };
            lists += 1;
            if rebuild(&list) != data {
                failures.push(format!("{name}: does not rebuild to the same bytes"));
            }
            let n = list.hotspots.len();
            sizes.insert(id, n);
            *per_card.entry(n).or_default() += 1;
            if n > DVD_BUTTONS {
                over_limit.push(format!("{name}: {n}"));
            }
            if !list.trailing.is_empty() {
                count(
                    &mut other,
                    format!("RLST with {} trailing words", list.trailing.len()),
                );
            }
            for h in &list.hotspots {
                let shape = if h.payload.is_empty() {
                    "plain".to_owned()
                } else {
                    "with payload".to_owned()
                };
                count(
                    &mut kinds,
                    format!("kind {:2} flags {:2}, {shape}", h.kind, h.flags),
                );
                let r = h.rect;
                if r.left < 0 || r.top < 0 || r.right > 544 || r.bottom > 333 {
                    count(&mut other, "rectangle past 544×333".into());
                }
                if let Some(card) = h.go_to_card()
                    && !cards.contains(&card)
                {
                    failures.push(format!("{name}: hotspot {} to no card {card}", h.index));
                }
            }
        }

        for id in archive
            .resources(HINT)
            .iter()
            .map(|r| r.id())
            .collect::<Vec<_>>()
        {
            let name = format!("{file} {HINT} {id}");
            let data = archive.read(HINT, id).unwrap();
            let list = match CursorList::parse(&data) {
                Ok(list) => list,
                Err(e) => {
                    count(&mut other, format!("HINT not understood: {e}"));
                    continue;
                }
            };
            if rebuild_cursors(&list) != data {
                failures.push(format!("{name}: does not rebuild to the same bytes"));
            }
            if !list.trailing.is_empty() {
                count(
                    &mut other,
                    format!("HINT with {} trailing words", list.trailing.len()),
                );
            }
            let hotspots = sizes.get(&id).copied().unwrap_or(0);
            for entry in &list.entries {
                if usize::from(entry.hotspot) >= hotspots {
                    failures.push(format!("{name}: no hotspot {}", entry.hotspot));
                }
                let (prefix, choices) = match &entry.cursor {
                    CursorChoice::Fixed(c) => ("", std::slice::from_ref(c)),
                    CursorChoice::Conditional { cursors, .. } => ("conditional: ", &cursors[..]),
                };
                for &c in choices {
                    count(&mut cursors, format!("{prefix}{}", cursor_name(c)));
                    if c != Cursor::Default && !images.contains(&c.id()) {
                        count(&mut other, format!("cursor {} without a WDIB", c.id()));
                    }
                }
            }
        }

        for id in archive
            .resources(CLRC)
            .iter()
            .map(|r| r.id())
            .collect::<Vec<_>>()
        {
            let name = format!("{file} {CLRC} {id}");
            match HotPoint::parse(&archive.read(CLRC, id).unwrap()) {
                Ok(p) if p.x < 16 && p.y < 16 => {}
                Ok(p) => failures.push(format!("{name}: hot point {p:?} outside 16×16")),
                Err(e) => failures.push(format!("{name}: {e}")),
            }
            if !images.contains(&id) {
                failures.push(format!("{name}: no {WDIB} {id}"));
            }
        }
    }

    eprintln!("{lists} hotspot lists");
    eprintln!("hotspots per card:");
    for (n, cards) in &per_card {
        eprintln!("  {n:2}: {cards}");
    }
    eprintln!(
        "over the {DVD_BUTTONS}-button limit: {}",
        over_limit.join(", ")
    );
    print("record kinds", &kinds);
    print("cursors", &cursors);
    print("other", &other);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    if lists > 0 {
        assert_eq!(lists, LISTS);
        assert_eq!(over_limit.len(), OVER_DVD_LIMIT);
    }
}
