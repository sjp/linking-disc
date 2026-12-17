use std::collections::BTreeSet;

use ld_ir::{Disc, Life, Page, Variable};
use ld_media::Screen;

use super::*;
use crate::limits::Limits;
use crate::registers::{GPRMS, allocate};

const CARRIED_PAGE: VariableId = VariableId(1);
const RED: VariableId = VariableId(2);
const BLUE: VariableId = VariableId(3);

fn page(mask: u16, name: &str) -> BookPage {
    BookPage {
        mask,
        name: name.to_owned(),
    }
}

/// Three pages that can be carried; a red book of three pages, bits 0, 1 and 3, and a
/// blue book of one.
fn pages() -> Pages {
    Pages {
        carried: CARRIED_PAGE,
        pages: [
            (2, "Blue library page"),
            (7, "Red library page"),
            (13, "White page"),
        ]
        .map(|(value, name)| Page {
            value,
            name: name.to_owned(),
        })
        .to_vec(),
        books: vec![
            Book {
                name: "Red book".to_owned(),
                variable: RED,
                pages: vec![
                    page(1, "Library"),
                    page(2, "Selenitic"),
                    page(8, "Stoneship"),
                ],
            },
            Book {
                name: "Blue book".to_owned(),
                variable: BLUE,
                pages: vec![page(1, "Library")],
            },
        ],
    }
}

/// The variables of [`pages`], for allocating, with the scenes left out.
fn disc() -> Disc {
    let variable = |id, values| Variable {
        id,
        values,
        initial: 0,
        life: Life::Progress,
    };
    Disc {
        scenes: Vec::new(),
        entry: SceneId(1),
        variables: vec![
            variable(CARRIED_PAGE, 14),
            variable(RED, 128),
            variable(BLUE, 128),
        ],
        checkpoints: None,
        pages: Some(pages()),
        opening: Vec::new(),
    }
}

fn lines(screen: &Screen) -> Vec<String> {
    match screen {
        Screen::List(s) => s.lines.clone(),
        other => panic!("not a list screen: {other:?}"),
    }
}

/// Runs `commands` on `gprms` until a jump: the menu of the scene it jumps to.
fn run(commands: &[Command], gprms: &mut [u16; GPRMS as usize]) -> u32 {
    let mut i = 0;
    while i < commands.len() {
        match commands[i] {
            Command::JumpMenu(to) => {
                assert_eq!(to.titleset, LOCAL);
                return to.menu;
            }
            Command::Set(set) => set.apply(gprms),
            Command::If { test, then } => {
                if !test.holds(gprms) {
                    i += usize::from(then);
                }
            }
        }
        i += 1;
    }
    panic!("the chain ends without a jump");
}

#[test]
fn each_screen_has_a_look_for_each_thing_it_can_show() {
    let screens = screens(&pages());
    let ids: Vec<SceneId> = screens.iter().map(|s| s.chain_scene().id).collect();
    assert_eq!(ids, (0..3).map(SceneId::pages).collect::<Vec<_>>());
    // Nothing or one of three pages; 2³ sets of the red book's pages; 2 of the blue's.
    let looks: Vec<usize> = screens.iter().map(|s| s.looks.len()).collect();
    assert_eq!(looks, [4, 8, 2]);
    let stills: BTreeSet<_> = screens
        .iter()
        .flat_map(|s| &s.looks)
        .map(|(scene, still)| {
            assert_eq!(scene.still, still.still);
            still.still
        })
        .collect();
    assert_eq!(stills.len(), 14);
    for screen in &screens {
        for (scene, _) in &screen.looks {
            assert_eq!(scene.id, SceneId::pages(screen.index));
        }
    }
}

#[test]
fn the_chain_shows_the_look_that_names_what_the_player_has() {
    let screens = screens(&pages());
    let disc = disc();
    for limits in [Limits::NATIVE, Limits::DVDAUTHOR] {
        let allocation = allocate(&disc, &limits).unwrap();
        let shown = |index: usize, carried: u16, red: u16, blue: u16| {
            let mut gprms = [0; GPRMS as usize];
            for (v, value) in [(CARRIED_PAGE, carried), (RED, red), (BLUE, blue)] {
                for set in allocation.fields[&v].set(value) {
                    set.apply(&mut gprms);
                }
            }
            let screen = &screens[index];
            let look = run(&screen.chain(&allocation), &mut gprms);
            let (_, still) = &screen.looks[look as usize - 1];
            (still.screen.heading().to_owned(), lines(&still.screen))
        };
        let carried = |value| shown(0, value, 127, 127);
        assert_eq!(carried(0), ("Page carried".into(), vec!["No page".into()]));
        assert_eq!(carried(4).1, ["No page"]);
        assert_eq!(
            carried(7),
            ("Page carried".into(), vec!["Red library page".into()])
        );
        assert_eq!(carried(13).1, ["White page"]);

        // Bits the screen does not list (4, and 64 for a book complete) change nothing.
        let red = |bits| shown(1, 13, bits, 127);
        assert_eq!(
            red(0),
            ("Red book".into(), vec!["No pages returned yet".into()])
        );
        assert_eq!(red(64 | 4).1, ["No pages returned yet"]);
        assert_eq!(red(1 | 8).1, ["Pages returned:", "Library", "Stoneship"]);
        assert_eq!(
            red(64 | 15).1,
            ["Pages returned:", "Library", "Selenitic", "Stoneship"]
        );
        assert_eq!(shown(2, 0, 15, 0).1, ["No pages returned yet"]);
        assert_eq!(shown(2, 0, 0, 3).1, ["Pages returned:", "Library"]);
    }
}

#[test]
fn next_leads_through_the_books_and_every_screen_goes_back_or_resumes() {
    let screens = screens(&pages());
    let back = [(PAUSE, SceneId::PAUSE_MENU), (RESUME, SceneId::DISPATCHER)];
    for screen in &screens {
        let mut expected = back.to_vec();
        if screen.index < 2 {
            expected.insert(0, (NEXT, SceneId::pages(screen.index + 1)));
        }
        for (scene, still) in &screen.looks {
            let targets: Vec<(ButtonId, SceneId)> = scene
                .buttons
                .iter()
                .map(|b| (b.id, b.action.go_to.unwrap()))
                .collect();
            assert_eq!(targets, expected);
            // The buttons are the screen's actions.
            let rects: Vec<SourceRect> = scene.buttons.iter().map(|b| b.rect).collect();
            assert_eq!(still.screen.button_rects(), rects);
        }
    }

    // Without books, the page carried's screen has no Next.
    let mut alone = pages();
    alone.books.clear();
    let screens = super::screens(&alone);
    assert_eq!(screens.len(), 1);
    let ids: Vec<ButtonId> = screens[0].looks[0].0.buttons.iter().map(|b| b.id).collect();
    assert_eq!(ids, [PAUSE, RESUME]);
}
