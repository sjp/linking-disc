//! Checks against the real source disc. It is not in the repository, so these tests
//! are ignored by default; run them with `cargo test -- --ignored` after putting the
//! image in `source/`.

use std::io::Read;
use std::path::PathBuf;

use ld_source::{EntryKind, NameSource, SourceIso};

fn disc_path() -> Option<PathBuf> {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../source/Myst Masterpiece Edition.iso");
    if path.is_file() {
        Some(path)
    } else {
        eprintln!("skipped: {} not found", path.display());
        None
    }
}

#[test]
#[ignore = "needs the real source disc in source/"]
fn lists_the_real_disc() {
    let Some(path) = disc_path() else { return };
    let mut source = SourceIso::open(&path).unwrap();
    assert_eq!(source.name_source(), NameSource::Joliet);
    assert!(source.files().count() > 0);
    for entry in source.entries() {
        assert!(entry.primary_path.is_some(), "{} unmatched", entry.path);
    }

    let myst = source.find_file("MYST.DAT").unwrap();
    assert_eq!(myst.path, "MYST.DAT");
    assert!(myst.size() > 0);
    let flyby = source.find_file("qtw/myst flyby.mov").unwrap();
    assert_eq!(flyby.path, "QTW/Myst FlyBy.mov");
    assert_eq!(flyby.kind, EntryKind::File);

    let size = flyby.size();
    let mut streamed = 0;
    let mut reader = source.open_file("QTW/Myst FlyBy.mov").unwrap();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        streamed += n as u64;
    }
    assert_eq!(streamed, size);
}
