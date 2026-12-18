//! The library journals of Myst Island, from the archive extracted from the real source
//! disc, lowered with state, compiled and played by `ld-vm`: from its first page, each
//! journal's buttons reach every page, each showing its own picture, and the journal
//! opens at the first page again each time it is entered. The keys are found by walking
//! to each journal, not written down. The archive is not in the repository, so the test
//! is ignored by default; run it with
//! `cargo test -p ld-vm --test real_journals -- --ignored --nocapture`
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
use ld_mohawk::{Archive, Opcode};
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

/// The page shown.
const PAGE: u32 = 1130;
/// The journals' cards.
const JOURNALS: [u16; 4] = [4047, 4060, 4068, 4080];
/// The handler a journal's `INIT` opens it with: the number of pages and the first
/// page's image are its first two arguments.
const BOOK_INIT: u16 = 200;

/// Each journal's pages and the image of its first page, by card.
type Journals = BTreeMap<u16, (u16, u16)>;

/// Myst Island lowered with state, compiled and started, with how each still is made
/// and each journal's pages and first page's image, or `None` without the archive.
fn player() -> Option<(Player, BTreeMap<ContentHash, Still>, Journals)> {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let books = JOURNALS
        .into_iter()
        .map(|card| {
            let entry = stack.cards[&card]
                .init
                .iter()
                .flat_map(|s| &s.entries)
                .find(|e| e.opcode == Opcode::Handler(BOOK_INIT))
                .unwrap();
            (card, (entry.args[0], entry.args[1]))
        })
        .collect();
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
    Some((Player::new(lowering.disc, &limits), lowering.stills, books))
}

/// The page image a still of a journal shows: the page drawn over the card's picture,
/// or the picture itself, which is the first page.
fn picture_of(still: &Still) -> u16 {
    match still.layers.as_slice() {
        [] => still.base.id,
        [layer] => layer.image.id,
        _ => panic!("{still:?}"),
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_page_of_every_journal_is_reached_and_it_opens_at_the_first() {
    let Some((mut p, stills, books)) = player() else {
        return;
    };
    for (&card, &(pages, first)) in &books {
        let journal = SceneId(card.into());
        p.walk_to(journal);
        assert_eq!(p.value(PAGE), 0);
        println!("to journal {card}: {} keys", p.keys.len());

        // Every state the keys reach without leaving the journal, from the first page.
        let vm = p.vm();
        let mut seen = BTreeSet::from([p.state]);
        let mut queue = VecDeque::from([p.state]);
        let mut reached = BTreeSet::new();
        while let Some(state) = queue.pop_front() {
            let page = p.value_in(&state, PAGE);
            let menu = p.program.menu(state.menu).unwrap();
            assert_eq!(picture_of(&stills[&menu.still.unwrap().hash]), first + page);
            reached.insert(page);
            for key in Key::ARROWS.into_iter().chain([Key::Enter]) {
                let next = vm.press(state, key).unwrap();
                if p.scene_in(&next) == journal && seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        assert_eq!(reached, (0..pages).collect(), "{card}");
        println!("{pages} pages, {} states in journal {card}", seen.len());

        // Forward one page; out of the journal and back, it opens at the first.
        let forward = |b: &ld_ir::Button| {
            matches!(b.action.effects.as_slice(), [Effect::Add { amount: 1, .. }])
        };
        assert!(p.try_use_where(forward));
        assert_eq!((p.scene(), p.value(PAGE)), (journal, 1));
        let shelf = p.disc.scene(journal).unwrap().buttons.iter().find_map(|b| {
            b.action
                .go_to
                .filter(|to| *to != journal && b.action.effects.is_empty())
        });
        p.walk_to(shelf.unwrap());
        p.walk_to(journal);
        assert_eq!(p.value(PAGE), 0);
    }
    p.replays();
}
