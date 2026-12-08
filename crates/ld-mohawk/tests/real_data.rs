//! Checks against the archives extracted from the real source disc. They are not in the
//! repository, so these tests are ignored by default; run them with
//! `cargo test -p ld-mohawk -- --ignored` after
//! `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::{Archive, Tag};
use ld_testkit::MohawkBuilder;

/// The `.dat` files of every extract stage output under `work/`.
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
    if paths.is_empty() {
        eprintln!("skipped: no extracted archives in {}", extract.display());
    }
    paths
}

#[test]
#[ignore = "needs archives extracted from the real source disc in work/"]
fn opens_every_extracted_archive_and_lists_its_types() {
    for path in archives() {
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap()))
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let types: Vec<Tag> = archive.types().collect();
        assert!(!types.is_empty(), "{}: no types", path.display());
        let summary: Vec<String> = types
            .iter()
            .map(|&t| format!("{t}×{}", archive.resources(t).len()))
            .collect();
        eprintln!("{}: {}", path.display(), summary.join(" "));

        for tag in types {
            let resources: Vec<_> = archive.resources(tag).to_vec();
            for resource in resources {
                let mut reader = archive.open_resource(tag, resource.id()).unwrap();
                let mut sink = Vec::new();
                reader.read_to_end(&mut sink).unwrap();
                assert_eq!(sink.len() as u64, u64::from(resource.size()));
                if let Some(name) = resource.name() {
                    let found = archive.resource_by_name(tag, name).unwrap();
                    assert_eq!(found.id(), resource.id());
                }
            }
        }
    }
}

#[test]
#[ignore = "needs archives extracted from the real source disc in work/"]
fn system_archive_is_a_single_rsfl_resource() {
    for path in archives() {
        if path.file_name().is_none_or(|n| n != "system.dat") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let mut archive = Archive::open(std::io::Cursor::new(bytes.clone())).unwrap();
        let rsfl = Tag(*b"RSFL");
        assert_eq!(archive.types().collect::<Vec<_>>(), [rsfl]);
        let resources = archive.resources(rsfl).to_vec();
        assert_eq!(resources.len(), 1);
        let data = archive.read(rsfl, resources[0].id()).unwrap();

        // The builder lays out an archive exactly like the disc does.
        let rebuilt = MohawkBuilder::new()
            .resource(*b"RSFL", resources[0].id(), None, &data)
            .build();
        assert_eq!(rebuilt, bytes);
    }
}
