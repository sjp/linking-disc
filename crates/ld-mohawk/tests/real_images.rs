//! Decodes every image resource of the archives extracted from the real source disc.
//! The archives are not in the repository, so these tests are ignored by default; run
//! them with `cargo test -p ld-mohawk --test real_images -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::{Archive, ImageEncoding, Tag, decode_image};

const PICT: Tag = Tag(*b"PICT");
const WDIB: Tag = Tag(*b"WDIB");
const VIEW: Tag = Tag(*b"VIEW");

/// Card images that are not 544×333 or 544×332: (archive, type, ID, width, height).
/// This one is a whole card, one pixel wider and taller than the rest.
const ODD_CARD_IMAGES: [(&str, Tag, u16, u32, u32); 1] = [("myst.dat", PICT, 4650, 545, 334)];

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

/// The image IDs a card names directly: the single image of image mode 0, or every
/// image of a mode 1 conditional block (`docs/formats/cards.md`).
fn card_image_ids(view: &[u8]) -> Vec<u16> {
    let words: Vec<u16> = view
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&w| u16::from_le_bytes(w))
        .collect();
    match words.get(1) {
        Some(0) => words.get(2).copied().into_iter().collect(),
        Some(1) => {
            let count = words.get(3).map_or(0, |&n| usize::from(n));
            words.iter().skip(4).take(count).copied().collect()
        }
        _ => Vec::new(),
    }
}

#[test]
#[ignore = "needs archives extracted from the real source disc in work/"]
fn decodes_every_image_resource() {
    let mut decoded = 0usize;
    let mut sizes: BTreeMap<(Tag, ImageEncoding, u32, u32), usize> = BTreeMap::new();
    let mut unsupported: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut failures = Vec::new();
    let mut card_images: BTreeMap<(Tag, ImageEncoding), usize> = BTreeMap::new();

    for path in archives() {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();

        let mut cards: BTreeSet<(Tag, u16)> = BTreeSet::new();
        for view in archive.resources(VIEW).to_vec() {
            let data = archive.read(VIEW, view.id()).unwrap();
            for id in card_image_ids(&data) {
                for tag in [PICT, WDIB] {
                    if archive.resource(tag, id).is_some() {
                        cards.insert((tag, id));
                    }
                }
            }
        }

        for tag in [PICT, WDIB] {
            for resource in archive.resources(tag).to_vec() {
                let name = format!("{file} {tag} {}", resource.id());
                let data = archive.read(tag, resource.id()).unwrap();
                let encoding = ImageEncoding::detect(&data);
                match decode_image(&data) {
                    Ok(image) => {
                        decoded += 1;
                        let (w, h) = image.dimensions();
                        *sizes.entry((tag, encoding, w, h)).or_default() += 1;
                        if cards.contains(&(tag, resource.id())) {
                            *card_images.entry((tag, encoding)).or_default() += 1;
                            let odd = ODD_CARD_IMAGES.contains(&(&*file, tag, resource.id(), w, h));
                            if !odd && (w != 544 || !(h == 333 || h == 332)) {
                                failures.push(format!("{name}: card image is {w}×{h}"));
                            }
                        }
                    }
                    Err(e) if e.is_unsupported() => {
                        if cards.contains(&(tag, resource.id())) {
                            failures.push(format!("{name}: card image: {e}"));
                        }
                        unsupported.entry(e.to_string()).or_default().push(name);
                    }
                    Err(e) => failures.push(format!("{name}: {e}")),
                }
            }
        }
    }

    eprintln!("decoded {decoded} images");
    for ((tag, encoding), count) in &card_images {
        eprintln!("  card images in {tag} {encoding:?}: {count}");
    }
    for ((tag, encoding, w, h), count) in &sizes {
        if *w >= 320 {
            eprintln!("  {tag} {encoding:?} {w}×{h}: {count}");
        }
    }
    let small: usize = sizes
        .iter()
        .filter(|((.., w, _), _)| *w < 320)
        .map(|(_, count)| count)
        .sum();
    eprintln!("  narrower than 320: {small}");
    let unsupported_count: usize = unsupported.values().map(Vec::len).sum();
    eprintln!("unsupported: {unsupported_count}");
    for (reason, names) in &unsupported {
        eprintln!("  {reason}: {}", names.join(", "));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
