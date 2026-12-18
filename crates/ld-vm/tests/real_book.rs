//! The combination book of Myst Island, from the archive extracted from the real source
//! disc, lowered with state, compiled and played by `ld-vm`: from the first page, the
//! book's buttons reach every page, each showing its own spread, and the book opens at
//! the first page again each time it is entered. The keys are found by walking to the
//! book, not written down. The archive is not in the repository, so the test is ignored
//! by default; run it with
//! `cargo test -p ld-vm --test real_book -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{ContentHash, Effect, SceneId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, Still, lower_stack_with_state, start_card};
use ld_vm::Key;

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// The book's page.
const PAGE: u32 = 1130;
/// The spreads, and the image of the first, as the book's `INIT` handler is told.
const PAGES: u16 = 150;
const FIRST_SPREAD: u16 = 5797;
/// The book, and where its way out leads.
const BOOK: SceneId = SceneId(4059);
const SHELF: SceneId = SceneId(4377);

/// Myst Island lowered with state, compiled and started, with how each still is made,
/// or `None` without the archive.
fn player() -> Option<(Player, BTreeMap<ContentHash, Still>)> {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    // Some scenes have more menus than a titleset holds, and the clock tower's gears
    // clips that could take more bytes than its menus hold, until the menus no play
    // reaches are pruned; the native writer takes up to 32,767 program chains in a
    // titleset's menu domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        menu_vob_bytes: u64::MAX,
        ..Limits::NATIVE
    };
    Some((Player::new(lowering.disc, &limits), lowering.stills))
}

/// The spread drawn over a still of the book.
fn spread_of(still: &Still) -> u16 {
    let [layer] = still.layers.as_slice() else {
        panic!("{still:?}");
    };
    layer.image.id - FIRST_SPREAD
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_page_is_reached_and_the_book_opens_at_the_first() {
    let Some((mut p, stills)) = player() else {
        return;
    };
    p.walk_to(BOOK);
    assert_eq!(p.value(PAGE), 0);
    println!("to the book: {} keys", p.keys.len());

    // Every state the keys reach without leaving the book, from the first page.
    let vm = p.vm();
    let mut seen = BTreeSet::from([p.state]);
    let mut queue = VecDeque::from([p.state]);
    let mut pages = BTreeSet::new();
    while let Some(state) = queue.pop_front() {
        let page = p.value_in(&state, PAGE);
        let menu = p.program.menu(state.menu).unwrap();
        assert_eq!(spread_of(&stills[&menu.still.unwrap().hash]), page);
        pages.insert(page);
        for key in Key::ARROWS.into_iter().chain([Key::Enter]) {
            let next = vm.press(state, key).unwrap();
            if p.scene_in(&next) == BOOK && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    assert_eq!(pages, (0..PAGES).collect());
    println!("{} states in the book", seen.len());

    // Forward five pages, then one; out of the book and back, it opens at the first.
    let forward = |n: u16| move |b: &ld_ir::Button| matches!(b.action.effects.as_slice(), [Effect::Add { amount, .. }] if *amount == n);
    assert!(p.try_use_where(forward(5)));
    assert!(p.try_use_where(forward(1)));
    assert_eq!((p.scene(), p.value(PAGE)), (BOOK, 6));
    p.walk_to(SHELF);
    p.walk_to(BOOK);
    assert_eq!(p.value(PAGE), 0);
    p.replays();
}
