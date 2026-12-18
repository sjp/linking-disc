//! The ages' red and blue pages, from the archives extracted from the real source disc:
//! each age but D'ni lowered alone with its state, compiled and played by `ld-vm` from
//! the card of each of its pages. Each page is taken, shown on the pages screen as
//! carried and kept by a save code made at the age's arrival, and put back; the pages
//! that something hides are taken once it is opened (Sirrus's bed drawer on Channelwood
//! and his bottom drawer on Stoneship). The archives are not in the repository, so the
//! test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_pages -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_compile::pages::NEXT;
use ld_compile::remote::JOURNAL;
use ld_compile::savecode::SaveCodes;
use ld_ir::{Life, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{ARRIVAL_CARDS, Age, NavGraph, Stack, lower_game, start_card};
use ld_vm::{Key, State};

/// An archive from the first extract stage output under `work/` that has it.
fn archive(name: &str) -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join(format!("files/{name}.dat")))
        .find(|p| p.is_file())
}

/// The page held.
const HELD: u32 = 1000;

/// How a page is reached on its card: the hotspots used first, in turn, then the
/// page's own.
struct PagePlace {
    card: u16,
    before: &'static [u32],
    page: u32,
    /// The held page's value, and its name on the pages screen.
    held: u16,
    name: &'static str,
}

/// Each age's pages. Sirrus's bed drawer (Channelwood, card 3318) and his bottom drawer
/// (Stoneship, card 2197) open with hotspot 0.
const AGES: [(&str, [PagePlace; 2]); 4] = [
    (
        "selen",
        [
            PagePlace {
                card: 1228,
                before: &[],
                page: 0,
                held: 8,
                name: "Red Selenitic page",
            },
            PagePlace {
                card: 1155,
                before: &[],
                page: 0,
                held: 2,
                name: "Blue Selenitic page",
            },
        ],
    ),
    (
        "mechan",
        [
            PagePlace {
                card: 6201,
                before: &[],
                page: 0,
                held: 9,
                name: "Red Mechanical page",
            },
            PagePlace {
                card: 6020,
                before: &[],
                page: 0,
                held: 3,
                name: "Blue Mechanical page",
            },
        ],
    ),
    (
        "stone",
        [
            PagePlace {
                card: 2197,
                before: &[0],
                page: 1,
                held: 10,
                name: "Red Stoneship page",
            },
            PagePlace {
                card: 2002,
                before: &[],
                page: 0,
                held: 4,
                name: "Blue Stoneship page",
            },
        ],
    ),
    (
        "channel",
        [
            PagePlace {
                card: 3318,
                before: &[0],
                page: 1,
                held: 11,
                name: "Red Channelwood page",
            },
            PagePlace {
                card: 3012,
                before: &[],
                page: 0,
                held: 5,
                name: "Blue Channelwood page",
            },
        ],
    ),
];

/// The age `name` lowered alone, its play starting on card `start`; `None` without its
/// archive.
fn player(name: &str, start: u16) -> Option<Player> {
    let Some(path) = archive(name) else {
        eprintln!("skipped: no extracted {name}.dat under work/extract");
        return None;
    };
    let mut a = Archive::open(BufReader::new(File::open(path).unwrap())).unwrap();
    let stack = Stack::read(name, &mut a).unwrap();
    let graph = NavGraph::build(&stack, start_card(name).unwrap()).unwrap();
    let mut ages = [Age {
        stack: &stack,
        graph: &graph,
        archive: &mut a,
    }];
    let mut disc = lower_game(&mut ages).unwrap().disc;
    disc.entry = SceneId(start.into());
    // The clock tower's gears have more looks than a titleset holds, and clips that
    // could take more bytes than its menus hold, until the menus no play reaches are
    // pruned; the native writer takes up to 32,767 program chains in a titleset's menu
    // domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        menu_vob_bytes: u64::MAX,
        ..Limits::NATIVE
    };
    Some(Player::new(disc, &limits))
}

impl Player {
    /// The first line of the pages screen of the page carried, from where play is.
    fn carried_shown(&self) -> String {
        let vm = self.vm();
        let paused = vm.press(self.state, Key::Menu).unwrap();
        let shown = vm
            .press(self.with_button(paused, JOURNAL), Key::Enter)
            .unwrap();
        let menu = self.program.menu(shown.menu).unwrap();
        assert_eq!(menu.button(shown.button).unwrap().source, NEXT);
        let still = menu.still.unwrap();
        let screen = &self
            .program
            .screens
            .iter()
            .find(|s| s.still == still)
            .unwrap()
            .screen;
        let ld_media::Screen::List(list) = screen else {
            panic!("{} is not a pages screen", menu.scene);
        };
        list.lines[0].clone()
    }

    /// `state` with the button that came from `source` selected.
    fn with_button(&self, state: State, source: ld_ir::ButtonId) -> State {
        let menu = self.program.menu(state.menu).unwrap();
        let button = menu.buttons.iter().find(|b| b.source == source).unwrap();
        State {
            button: button.number,
            ..state
        }
    }

    /// The held page as loading a save code made now, at `checkpoint`, gives it back.
    fn held_page_saved(&self, checkpoint: SceneId) -> u16 {
        let codes = SaveCodes::new(&self.disc).unwrap().unwrap();
        let values: BTreeMap<VariableId, u16> = self
            .disc
            .variables
            .iter()
            .filter(|v| v.life == Life::Progress)
            .map(|v| (v.id, self.value(v.id.0)))
            .collect();
        let code = codes.encode(checkpoint, &values).unwrap();
        codes.decode(&code).unwrap().values[&VariableId(HELD)]
    }
}

#[test]
#[ignore = "needs the real game data: run `linking-disc extract` first"]
fn every_age_s_pages_are_taken_shown_and_saved() {
    for (name, places) in AGES {
        let arrival = ARRIVAL_CARDS.iter().find(|a| a.0 == name).unwrap().1;
        let checkpoint = SceneId(arrival.into());
        for place in places {
            let Some(mut p) = player(name, place.card) else {
                return;
            };
            assert_eq!(p.carried_shown(), "No page");
            if !place.before.is_empty() {
                assert!(!p.shows(place.page), "{name}: the page is hidden");
            }
            for &hotspot in place.before {
                p.use_hotspot(hotspot);
            }
            p.use_hotspot(place.page);
            assert_eq!(p.value(HELD), place.held, "{name} {}", place.card);
            assert_eq!(p.carried_shown(), place.name);
            assert_eq!(p.held_page_saved(checkpoint), place.held);
            // Put back where it was taken.
            p.use_hotspot(place.page);
            assert_eq!(p.value(HELD), 0);
            assert_eq!(p.carried_shown(), "No page");
            println!("{name}: {} taken and put back", place.name);
        }
    }
}
