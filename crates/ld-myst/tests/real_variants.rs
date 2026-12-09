//! Counts the stills and menus of every card of the archives extracted from the real
//! source disc, and prints them per age, with the cards that need the most. The
//! archives are not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-myst --test real_variants -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::Archive;
use ld_myst::{Checkpoints, Stack, Variants};

/// The archives with cards, by file name without `.dat`.
const ARCHIVES: [&str; 8] = [
    "myst", "channel", "mechan", "selen", "stone", "dunny", "intro", "credits",
];

/// Cards with more stills than this are listed.
const LISTED: u128 = 98;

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
fn count_variants() {
    let Some(dir) = files() else {
        eprintln!("skipped: no extracted archives under work/extract");
        return;
    };
    let (mut stills, mut menus) = (0u128, 0u128);
    let (mut small_stills, mut small_menus) = (0u128, 0u128);
    for age in ARCHIVES {
        let path = dir.join(format!("{age}.dat"));
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let stack = Stack::read(age, &mut archive).unwrap();
        let variants = Variants::count(&stack);
        let large: Vec<_> = variants
            .cards
            .iter()
            .filter(|c| c.stills > LISTED || c.menus > LISTED)
            .collect();
        let large_stills: u128 = large.iter().map(|c| c.stills).fold(0, u128::saturating_add);
        let large_menus: u128 = large.iter().map(|c| c.menus).fold(0, u128::saturating_add);
        println!(
            "{age}: {} cards, {} vary; {} stills, {} menus; without the {} cards over {LISTED}: {} stills, {} menus",
            variants.cards.len(),
            variants.varying(),
            variants.stills(),
            variants.menus(),
            large.len(),
            variants.stills() - large_stills,
            variants.menus() - large_menus,
        );
        for c in &large {
            println!(
                "  card {}: {} stills, {} menus, on {:?}",
                c.card, c.stills, c.menus, c.depends_on
            );
        }
        stills = stills.saturating_add(variants.stills());
        menus = menus.saturating_add(variants.menus());
        small_stills += variants.stills() - large_stills;
        small_menus += variants.menus() - large_menus;
        assert!(
            variants
                .cards
                .iter()
                .all(|c| c.stills >= 1 && c.menus >= c.stills)
        );
    }
    println!(
        "all: {stills} stills, {menus} menus; without the large cards: {small_stills} stills, {small_menus} menus"
    );
    let checkpoints = Checkpoints::count();
    println!(
        "checkpoints: {} states of progress, {} with the arrival point ({} bits)",
        checkpoints.progress,
        checkpoints.with_arrival,
        checkpoints.bits()
    );
}
