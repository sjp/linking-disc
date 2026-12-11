//! The pages screens, on the synthetic disc with state given pages: the dial as the
//! page carried and the flags as a book. In every state play reaches, the pause menu's
//! *Journal and pages* shows the page the dial names, *Next* the flags set, and the
//! screens lead back to the pause menu and to play as it was. Then on a synthetic stack
//! shaped like Myst Island's library, lowered with state: the page taken is the page
//! the screen shows. Last on synthetic stacks read as each of the other ages, with
//! their red and blue pages (Channelwood's red one in Sirrus's bed drawer, which opens
//! and shuts by the age's handlers): each page is taken, shown as carried and kept by a
//! save code.

mod common;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Cursor as Bytes;

use common::Player;

use ld_compile::pages::{NEXT, PAUSE, RESUME, book_screen, carried_screen};
use ld_compile::remote::JOURNAL;
use ld_compile::savecode::SaveCodes;
use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, allocate, compile};
use ld_ir::{
    Book, BookPage, Disc, Life, MediaRef, Page, Pages, SceneId, VariableId, VideoStandard,
};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::script;
use ld_testkit::picture::direct_pict;
use ld_testkit::state::{DIAL, FLAGS, stateful_disc};
use ld_testkit::{CardBuilder, CardScriptBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::{Finding, FindingKind, Key, Options, State, Vm, check};

/// The pages: the dial's values 1 to 5 each a page, and the three flags a book.
fn pages() -> Pages {
    Pages {
        carried: DIAL,
        pages: (1..=5)
            .map(|value| Page {
                value,
                name: format!("Page {value}"),
            })
            .collect(),
        books: vec![Book {
            name: "Flags".to_owned(),
            variable: FLAGS,
            pages: (0..3)
                .map(|bit| BookPage {
                    mask: 1 << bit,
                    name: format!("Flag {bit}"),
                })
                .collect(),
        }],
    }
}

fn disc() -> Disc {
    let mut disc = stateful_disc();
    disc.pages = Some(pages());
    disc.validate().unwrap();
    disc
}

fn program(disc: &Disc, limits: &Limits) -> CompiledDisc {
    compile(
        disc,
        &AdjacencyOverrides::default(),
        VideoStandard::Pal,
        limits,
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// Both backends' limits, titlesets small enough to spread the menus over several,
/// and program chains so small that every chain is split.
fn all_limits() -> Vec<Limits> {
    let mut all = vec![Limits::NATIVE, Limits::DVDAUTHOR];
    for base in [Limits::NATIVE, Limits::DVDAUTHOR] {
        all.push(Limits {
            menus_per_titleset: 12,
            ..base
        });
    }
    for commands_per_pgc in [3, 4, 6] {
        all.push(Limits {
            commands_per_pgc,
            ..Limits::NATIVE
        });
    }
    all
}

/// What each still of the pages screens shows: the page carried (0 for none), or the
/// flags set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shows {
    Carried(u16),
    Flags(u16),
}

fn screens() -> BTreeMap<MediaRef, Shows> {
    let pages = pages();
    let book = &pages.books[0];
    let mut out = BTreeMap::from([(carried_screen(None, true).still(), Shows::Carried(0))]);
    for p in &pages.pages {
        out.insert(
            carried_screen(Some(&p.name), true).still(),
            Shows::Carried(p.value),
        );
    }
    for set in 0..8u16 {
        let returned: Vec<&BookPage> = book.pages.iter().filter(|p| set & p.mask != 0).collect();
        out.insert(
            book_screen(book, &returned, false).still(),
            Shows::Flags(set),
        );
    }
    out
}

/// Every state the machine reaches from first play.
fn reachable(vm: &Vm<'_>) -> BTreeSet<State> {
    let start = vm.start().unwrap();
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(state) = queue.pop_front() {
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            if seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    seen
}

/// `state` with the button that came from `source` selected.
fn select(program: &CompiledDisc, state: State, source: ld_ir::ButtonId) -> State {
    let menu = program.menu(state.menu).unwrap();
    let button = menu.buttons.iter().find(|b| b.source == source).unwrap();
    State {
        button: button.number,
        ..state
    }
}

#[test]
fn every_reachable_state_shows_the_page_carried_and_the_book_s_pages() {
    let disc = disc();
    let table = screens();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        let allocation = allocate(&disc, &limits).unwrap();
        let vm = Vm::new(&program);
        let scene = |state: &State| program.menu(state.menu).unwrap().scene;
        let shows = |state: &State| {
            let still = program.menu(state.menu).unwrap().still.unwrap();
            table[&still]
        };
        let mut carried = BTreeSet::new();
        let mut flags = BTreeSet::new();
        for state in reachable(&vm) {
            if scene(&state).is_screen() {
                continue;
            }
            let value = |v| allocation.fields[&v].value(&state.registers.gprms);
            let (dial, set) = (value(DIAL), value(FLAGS));

            // Menu, Journal and pages: the page carried.
            let paused = vm.press(state, Key::Menu).unwrap();
            let shown = vm
                .press(select(&program, paused, JOURNAL), Key::Enter)
                .unwrap();
            assert_eq!(scene(&shown), SceneId::pages(0), "{limits:?}");
            assert_eq!(shows(&shown), Shows::Carried(dial), "{limits:?}");
            carried.insert(dial);
            let menu = program.menu(shown.menu).unwrap();
            assert_eq!(menu.button(shown.button).unwrap().source, NEXT);

            // Next: the book.
            let book = vm.press(shown, Key::Enter).unwrap();
            assert_eq!(scene(&book), SceneId::pages(1), "{limits:?}");
            assert_eq!(shows(&book), Shows::Flags(set), "{limits:?}");
            flags.insert(set);

            // Back to the pause menu, and on to play as it was, from either screen.
            for from in [shown, book] {
                let pause = vm.press(select(&program, from, PAUSE), Key::Enter).unwrap();
                assert_eq!(scene(&pause), SceneId::PAUSE_MENU);
                let resumed = vm.press(pause, Key::Enter).unwrap();
                assert_eq!(resumed.menu, state.menu, "{limits:?}");
                let resumed = vm
                    .press(select(&program, from, RESUME), Key::Enter)
                    .unwrap();
                assert_eq!(resumed.menu, state.menu, "{limits:?}");
                let scratch = usize::from(ld_compile::ProgramRegister::Scratch.gprm());
                for g in 0..resumed.registers.gprms.len() {
                    if g != scratch {
                        assert_eq!(resumed.registers.gprms[g], state.registers.gprms[g]);
                    }
                }
            }
        }
        assert_eq!(carried, (0..6).collect(), "{limits:?}");
        assert_eq!(flags, (0..8).collect(), "{limits:?}");
    }
}

#[test]
fn the_checks_pass_with_the_pages_screens() {
    let disc = disc();
    for limits in all_limits() {
        let program = program(&disc, &limits);
        // Some menus of the disc's own scenes are never shown; every look of the pages
        // screens is.
        let options = Options {
            allow: [FindingKind::UnusedMenu].into(),
            ..Options::default()
        };
        let report = check(&program, &options);
        assert!(report.passed(), "{limits:?}: {:?}", report.findings);
        for finding in &report.allowed {
            let Finding::UnusedMenu { scene, .. } = finding else {
                panic!("{finding}");
            };
            assert!(!scene.is_screen(), "{limits:?}: {finding}");
        }
        // The title and pause menus, then 6 looks of the page carried and 8 of the book.
        assert_eq!(program.screens.len(), 2 + 6 + 8, "{limits:?}");
        for (at, n) in program.command_counts(limits.authoring) {
            assert!(n <= limits.commands_per_pgc, "{at}: {n}");
        }
    }
}

// Opcode 3 takes a page.
const TAKE_PAGE: u16 = 3;
// Catalogue numbers of Myst Island: the red and blue library pages in their place, and
// the held page and its values for them.
const RED_LIBRARY_PAGE: u16 = 102;
const BLUE_LIBRARY_PAGE: u16 = 103;
const HELD_PAGE: u32 = 1000;
const RED: u16 = 7;
const BLUE: u16 = 1;

/// The hotspot of each page on its card.
const PAGE_HOTSPOT: u32 = 0;
const ENABLED: u16 = 2;

/// The cards: the red page's, a hall between, and the blue page's.
const RED_CARD: SceneId = SceneId(1);
const HALL: SceneId = SceneId(2);
const BLUE_CARD: SceneId = SceneId(3);

/// The stack, read as Myst Island's library: card 1 with the red page and a way to the
/// hall, 2 the hall with ways to 1 and 3, and 3 with the blue page and a way to the
/// hall.
fn library() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let rect = |n: i16| [10 + 60 * n, 100, 60 + 60 * n, 200];
    let take = |variable| script(&[(TAKE_PAGE, variable, &[])]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    for (id, hotspots) in [
        (
            1,
            HotspotListBuilder::new()
                .hotspot(5, ENABLED, rect(0), 0, &take(RED_LIBRARY_PAGE))
                .go_to(0, rect(1), 2),
        ),
        (
            2,
            HotspotListBuilder::new()
                .go_to(0, rect(0), 1)
                .go_to(0, rect(1), 3),
        ),
        (
            3,
            HotspotListBuilder::new()
                .hotspot(5, ENABLED, rect(0), 0, &take(BLUE_LIBRARY_PAGE))
                .go_to(0, rect(1), 2),
        ),
    ] {
        let view = CardBuilder::new()
            .image(101)
            .references(id, 0, 0, 0)
            .build();
        archive = archive.resource(*b"VIEW", id, None, &view).resource(
            *b"RLST",
            id,
            None,
            &hotspots.build(),
        );
    }
    Archive::open(Bytes::new(archive.build())).unwrap()
}

impl Player {
    /// The page carried and the red and blue books' pages, as the pages screens show
    /// them from where play is: the lines of each screen, by its heading.
    fn pages_shown(&self) -> Vec<(String, Vec<String>)> {
        let vm = self.vm();
        let paused = vm.press(self.state, Key::Menu).unwrap();
        let mut at = vm
            .press(select(&self.program, paused, JOURNAL), Key::Enter)
            .unwrap();
        let mut out = Vec::new();
        loop {
            let menu = self.program.menu(at.menu).unwrap();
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
            out.push((list.heading.clone(), list.lines.clone()));
            if menu.button(at.button).unwrap().source != NEXT {
                return out;
            }
            at = vm.press(at, Key::Enter).unwrap();
        }
    }
}

#[test]
fn the_page_taken_is_the_page_the_screen_shows() {
    let mut archive = library();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, 1).unwrap();
    let disc = lower_stack_with_state(&stack, &graph, &mut archive)
        .unwrap()
        .disc;
    // Both library pages can be carried, and each goes in its book.
    let pages = disc.pages.as_ref().unwrap();
    assert_eq!(pages.carried, VariableId(HELD_PAGE));
    let names: Vec<&str> = pages.pages.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Blue library page", "Red library page"]);

    let mut p = Player::new(disc, &Limits::NATIVE);
    assert_eq!(p.scene(), RED_CARD);
    let none = |carried: &str| {
        vec![
            ("Page carried".to_owned(), vec![carried.to_owned()]),
            (
                "Red book".to_owned(),
                vec!["No pages returned yet".to_owned()],
            ),
            (
                "Blue book".to_owned(),
                vec!["No pages returned yet".to_owned()],
            ),
        ]
    };
    assert_eq!(p.pages_shown(), none("No page"));

    // Take the red page: the screen shows it, wherever play goes.
    p.use_hotspot(PAGE_HOTSPOT);
    assert_eq!(p.value(HELD_PAGE), RED);
    assert_eq!(p.pages_shown(), none("Red library page"));
    p.walk_to(HALL);
    assert_eq!(p.pages_shown(), none("Red library page"));

    // Take the blue one instead: the red goes back to its place.
    p.walk_to(BLUE_CARD);
    p.use_hotspot(PAGE_HOTSPOT);
    assert_eq!(p.value(HELD_PAGE), BLUE);
    assert_eq!(p.pages_shown(), none("Blue library page"));

    // Put it back: nothing carried.
    p.use_hotspot(PAGE_HOTSPOT);
    assert_eq!(p.value(HELD_PAGE), 0);
    assert_eq!(p.pages_shown(), none("No page"));
    p.replays();
}

// Opcode 1 sets a variable.
const SET_VARIABLE: u16 = 1;
/// Channelwood's Sirrus's bed, whose drawer hides the age's red page: the card, the
/// drawer open (catalogue number), and the handlers that open it and that shut it as
/// the card is entered. The card's hotspots: the drawer, the page, the drawer again to
/// shut it, and the way back.
const BED: u16 = 3318;
const BED_DRAWER: u16 = 18;
const OPEN_DRAWER: u16 = 118;
const SHUT_DRAWER: u16 = 203;
const DRAWER_HOTSPOT: u32 = 0;
const BED_PAGE_HOTSPOT: u32 = 1;
const SHUT_HOTSPOT: u32 = 11;

/// The other ages: the archive, the place a save code names (the age's arrival card),
/// the held page's values of its red and blue pages, and its name on them.
const AGES: [(&str, u16, u16, u16, &str); 4] = [
    ("selen", 1282, 8, 2, "Selenitic"),
    ("mechan", 6122, 9, 3, "Mechanical"),
    ("stone", 2029, 10, 4, "Stoneship"),
    ("channel", 3137, 11, 5, "Channelwood"),
];

/// A stack read as an age: its arrival card `arrival` with the red page (hotspot 0) and
/// a way to the next card (1), which has the blue page (0) and a way back (1). In
/// Channelwood the arrival's hotspot 0 leads instead to Sirrus's bed, laid out as in the
/// game, with the red page in its drawer.
fn age(stack: &str, arrival: u16) -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let rect = |n: i16| [10 + 30 * n, 100, 40 + 30 * n, 200];
    let take = |variable| script(&[(TAKE_PAGE, variable, &[])]);
    let mut cards = Vec::new();
    if stack == "channel" {
        cards.push((
            arrival,
            HotspotListBuilder::new()
                .go_to(0, rect(0), BED)
                .go_to(0, rect(1), arrival + 1),
            None,
        ));
        let mut bed = HotspotListBuilder::new()
            .hotspot(5, ENABLED, rect(0), 0, &script(&[(OPEN_DRAWER, 0, &[])]))
            .hotspot(5, 0, rect(1), 0, &take(RED_LIBRARY_PAGE));
        for n in 2..11 {
            bed = bed.hotspot(0, 4, rect(n), 0, &[]);
        }
        let shut = script(&[(SET_VARIABLE, BED_DRAWER, &[0])]);
        cards.push((
            BED,
            bed.hotspot(5, 0, rect(11), 0, &shut)
                .go_to(0, rect(12), arrival),
            Some(SHUT_DRAWER),
        ));
    } else {
        cards.push((
            arrival,
            HotspotListBuilder::new()
                .hotspot(5, ENABLED, rect(0), 0, &take(RED_LIBRARY_PAGE))
                .go_to(0, rect(1), arrival + 1),
            None,
        ));
    }
    cards.push((
        arrival + 1,
        HotspotListBuilder::new()
            .hotspot(5, ENABLED, rect(0), 0, &take(BLUE_LIBRARY_PAGE))
            .go_to(0, rect(1), arrival),
        None,
    ));
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    for (id, hotspots, init) in cards {
        let view = CardBuilder::new()
            .image(101)
            .references(id, 0, if init.is_some() { id } else { 0 }, 0)
            .build();
        archive = archive.resource(*b"VIEW", id, None, &view).resource(
            *b"RLST",
            id,
            None,
            &hotspots.build(),
        );
        if let Some(handler) = init {
            let entries = CardScriptBuilder::new().entry(0, handler, 0, &[], None);
            archive = archive.resource(*b"INIT", id, None, &entries.build());
        }
    }
    Archive::open(Bytes::new(archive.build())).unwrap()
}

impl Player {
    /// The held page as a save code made now, at `checkpoint`, gives it back.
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
        codes.decode(&code).unwrap().values[&VariableId(HELD_PAGE)]
    }
}

#[test]
fn each_age_s_pages_are_taken_shown_and_saved() {
    for (name, arrival, red, blue, place) in AGES {
        let mut archive = age(name, arrival);
        let stack = Stack::read(name, &mut archive).unwrap();
        let graph = NavGraph::build(&stack, arrival).unwrap();
        let disc = lower_stack_with_state(&stack, &graph, &mut archive)
            .unwrap()
            .disc;
        let pages = disc.pages.as_ref().unwrap();
        let names: Vec<&str> = pages.pages.iter().map(|p| p.name.as_str()).collect();
        let (red_name, blue_name) = (format!("Red {place} page"), format!("Blue {place} page"));
        assert_eq!(names, [blue_name.as_str(), red_name.as_str()], "{name}");

        let mut p = Player::new(disc, &Limits::NATIVE);
        let start = SceneId(arrival.into());
        assert_eq!(p.scene(), start);
        let carried = |p: &Player| p.pages_shown()[0].1[0].clone();
        assert_eq!(carried(&p), "No page");

        // Sirrus's bed drawer hides Channelwood's red page until it is opened, and
        // shuts again.
        if name == "channel" {
            p.walk_to(SceneId(BED.into()));
            assert!(!p.shows(BED_PAGE_HOTSPOT) && !p.shows(SHUT_HOTSPOT));
            p.use_hotspot(DRAWER_HOTSPOT);
            assert!(!p.shows(DRAWER_HOTSPOT));
            p.use_hotspot(SHUT_HOTSPOT);
            assert!(!p.shows(BED_PAGE_HOTSPOT));
            p.use_hotspot(DRAWER_HOTSPOT);
            p.use_hotspot(BED_PAGE_HOTSPOT);
        } else {
            p.use_hotspot(PAGE_HOTSPOT);
        }
        assert_eq!(p.value(HELD_PAGE), red, "{name}");
        assert_eq!(carried(&p), red_name);
        assert_eq!(p.held_page_saved(start), red);

        // The blue page instead: the red one goes back to its place.
        p.walk_to(SceneId(u32::from(arrival) + 1));
        p.use_hotspot(PAGE_HOTSPOT);
        assert_eq!(p.value(HELD_PAGE), blue, "{name}");
        assert_eq!(carried(&p), blue_name);
        assert_eq!(p.held_page_saved(start), blue);

        // Put back: nothing carried.
        p.use_hotspot(PAGE_HOTSPOT);
        assert_eq!(p.value(HELD_PAGE), 0);
        assert_eq!(carried(&p), "No page");
        p.replays();
    }
}
