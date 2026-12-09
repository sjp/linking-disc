//! The pages screens, on the synthetic disc with state given pages: the dial as the
//! page carried and the flags as a book. In every state play reaches, the pause menu's
//! *Journal and pages* shows the page the dial names, *Next* the flags set, and the
//! screens lead back to the pause menu and to play as it was.

mod common;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ld_compile::pages::{NEXT, PAUSE, RESUME, book_screen, carried_screen};
use ld_compile::remote::JOURNAL;
use ld_compile::{AdjacencyOverrides, CompiledDisc, Limits, allocate, compile};
use ld_ir::{Book, BookPage, Disc, MediaRef, Page, Pages, SceneId, VideoStandard};
use ld_testkit::state::{DIAL, FLAGS, stateful_disc};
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
