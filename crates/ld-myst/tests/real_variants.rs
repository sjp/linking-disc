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

/// Cards with more stills or menus than this are listed.
const LISTED: u128 = 98;

/// The combination panels, whose combinations cannot each be a still: the fireplace
/// grid, the rocket's sliders, the sound lock and the code lock. Totals are also given
/// without them.
const PANELS: [(&str, u16); 4] = [
    ("myst", 4162),
    ("myst", 4530),
    ("selen", 1147),
    ("mechan", 6267),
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
fn count_variants() {
    let Some(dir) = files() else {
        eprintln!("skipped: no extracted archives under work/extract");
        return;
    };
    let (mut stills, mut menus) = (0u128, 0u128);
    for age in ARCHIVES {
        let path = dir.join(format!("{age}.dat"));
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let stack = Stack::read(age, &mut archive).unwrap();
        let variants = Variants::count(&stack);
        assert!(
            variants
                .cards
                .iter()
                .all(|c| c.stills >= 1 && c.menus >= c.stills)
        );
        let panel = |card: u16| PANELS.contains(&(age, card));
        let (age_stills, age_menus) = variants
            .cards
            .iter()
            .filter(|c| !panel(c.card))
            .fold((0u128, 0u128), |(s, m), c| (s + c.stills, m + c.menus));
        println!(
            "{age}: {} cards, {} vary; without the panels {age_stills} stills, {age_menus} menus",
            variants.cards.len(),
            variants.varying(),
        );
        for c in &variants.cards {
            if c.stills > LISTED || c.menus > LISTED {
                let mark = if panel(c.card) { " (panel)" } else { "" };
                println!(
                    "  card {}{mark}: {} stills, {} menus, on {:?}",
                    c.card, c.stills, c.menus, c.depends_on
                );
            }
        }
        stills += age_stills;
        menus += age_menus;
    }
    println!("all, without the panels: {stills} stills, {menus} menus");
    let checkpoints = Checkpoints::count();
    println!(
        "checkpoints: {} states of progress, {} with the arrival point ({} bits)",
        checkpoints.progress,
        checkpoints.with_arrival,
        checkpoints.bits()
    );
}
