//! Checks against the real source disc. It is not in the repository, so these tests
//! are ignored by default; run them with `cargo test -- --ignored` after putting the
//! image in `source/`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use ld_source::{
    BLOCK_SIZE, EntryKind, InputIdentity, KNOWN_INPUTS, NameSource, SourceIso, identify,
};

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

#[test]
#[ignore = "needs the real source disc in source/"]
fn the_real_disc_is_a_known_input() {
    let Some(path) = disc_path() else { return };
    let identity = identify(&path).unwrap();
    let InputIdentity::Known(known) = identity else {
        panic!("not a known input: {identity:?}");
    };
    assert_eq!(known, &KNOWN_INPUTS[0]);
    assert_eq!(std::fs::metadata(&path).unwrap().len(), known.size);

    // The volume identifier is bytes 40..72 of the primary volume descriptor.
    let mut file = File::open(&path).unwrap();
    file.seek(SeekFrom::Start(16 * BLOCK_SIZE as u64 + 40))
        .unwrap();
    let mut volume_id = [0u8; 32];
    file.read_exact(&mut volume_id).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&volume_id).trim_end(),
        known.volume_id
    );
}
