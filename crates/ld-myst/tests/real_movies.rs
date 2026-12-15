//! Checks the table of movie positions against the movies and archives extracted from the
//! real source disc: every name in the table is a movie on the disc, every card it names
//! is a card of its archive, and every movie on the disc has its place, from a movie
//! hotspot or from the table. The disc's files are not in the repository, so the test is
//! ignored by default; run it with
//! `cargo test -p ld-myst --test real_movies -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use ld_cache::fs::sorted_dir_entries;
use ld_mohawk::{Action, Archive};
use ld_myst::{MOVIE_POSITIONS, MoviePlace, Stack, movie_name};

/// The archives whose cards play movies, by file name without `.dat`.
const ARCHIVES: [&str; 7] = [
    "myst", "channel", "mechan", "selen", "stone", "dunny", "intro",
];

/// The number of movies on the disc.
const MOVIES: usize = 202;

/// The extract stage output's `files/` directory under `work/` that has every archive
/// and the movies.
fn files() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files"))
        .find(|d| {
            d.join("qtw").is_dir()
                && ARCHIVES
                    .iter()
                    .all(|a| d.join(format!("{a}.dat")).is_file())
        })
}

/// Every movie under `dir`, named as the table names them.
fn movies_in(dir: &Path, prefix: &str, out: &mut BTreeSet<String>) {
    for entry in sorted_dir_entries(dir).unwrap() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if path.is_dir() {
            movies_in(&path, &format!("{prefix}{name}/"), out);
        } else if let Some(stem) = name.strip_suffix(".mov") {
            out.insert(format!("{prefix}{stem}"));
        }
    }
}

/// The movies an action names.
fn named(action: &Action, out: &mut Vec<String>) {
    match action {
        Action::Movie { path, .. } => out.push(movie_name(path)),
        Action::Switch { branches, .. } => branches.iter().for_each(|b| named(b, out)),
        _ => {}
    }
}

#[test]
#[ignore = "needs the archives and movies extracted from the real source disc in work/"]
fn every_movie_has_its_place() {
    let Some(dir) = files() else {
        eprintln!("skipped: no extracted archives and movies under work/extract");
        return;
    };
    let mut on_disc = BTreeSet::new();
    movies_in(&dir.join("qtw"), "", &mut on_disc);
    assert_eq!(on_disc.len(), MOVIES);

    let mut stacks = BTreeMap::new();
    let mut by_hotspot = BTreeSet::new();
    for name in ARCHIVES {
        let path = dir.join(format!("{name}.dat"));
        let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
        let stack = Stack::read(name, &mut archive).unwrap();
        for card in stack.cards.values() {
            for hotspot in &card.hotspots {
                let mut names = Vec::new();
                if let Ok(action) = &hotspot.action {
                    named(action, &mut names);
                }
                by_hotspot.extend(names);
            }
        }
        stacks.insert(name, stack);
    }

    let mut by_table = BTreeSet::new();
    let (mut placed, mut full_screen, mut fly_bys, mut unsettled) = (0, 0, 0, 0);
    for entry in MOVIE_POSITIONS {
        assert!(
            on_disc.contains(entry.movie),
            "{} is not on the disc",
            entry.movie
        );
        assert!(
            !by_hotspot.contains(entry.movie),
            "{} is named by a movie hotspot, which gives its place",
            entry.movie
        );
        let stack = &stacks[entry.stack];
        let card = match entry.place {
            MoviePlace::Card { card, .. } => {
                placed += 1;
                Some(card)
            }
            MoviePlace::FullScreen { card } => {
                full_screen += 1;
                Some(card)
            }
            MoviePlace::Unsettled { card } => {
                unsettled += 1;
                Some(card)
            }
            MoviePlace::FlyBy => {
                fly_bys += 1;
                None
            }
        };
        if let Some(card) = card {
            assert!(
                stack.cards.contains_key(&card),
                "{}: card {card} is not in {}",
                entry.movie,
                entry.stack
            );
        }
        by_table.insert(entry.movie);
    }

    let unplaced: Vec<&String> = on_disc
        .iter()
        .filter(|m| !by_hotspot.contains(*m) && !by_table.contains(m.as_str()))
        .collect();
    assert!(unplaced.is_empty(), "no place for {unplaced:?}");
    println!(
        "{} movies: {} by movie hotspots, {} by the table ({placed} places on cards, \
         {full_screen} full screen, {fly_bys} fly-bys, {unsettled} unsettled)",
        on_disc.len(),
        by_hotspot.len(),
        by_table.len()
    );
}
