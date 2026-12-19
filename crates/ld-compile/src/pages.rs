//! The pages screens: the page the player carries, then the pages put in each book,
//! which the pause menu's *Journal and pages* shows.
//!
//! Each is a scene of the disc's own ([`SceneId::pages`]): a [`ListScreen`] for each
//! thing it can show, with *Next* (but on the last), *Pause menu* and *Resume*, and a
//! chain of commands, which entering the scene runs. The screen of the page carried
//! has a look for each page that can be carried and one for nothing; a book's screen
//! has one for each set of its pages put in. The chain reads the state register of the
//! variable into `g1` ([`ProgramRegister::Scratch`]), keeping only the book's pages'
//! bits for a book, and a compare per look then shows the look of its value, the last
//! look (nothing carried, no pages) for any other. That is 1 + pages + Σ 2^(book's
//! pages) screens, whatever the number of states.
//!
//! In the original a page is only ever put down where it was found, or into a book;
//! the screens therefore only show what the player has, and change nothing.

use ld_ir::{
    Action, Book, BookPage, Button, ButtonHint, ButtonId, Comparison, Pages, Scene, SceneId,
    SourceRect, VariableId,
};
use ld_media::{LIST_LINES, ListScreen, SCREEN_SIZE};

use crate::program::{Command, MenuRef, Test};
use crate::registers::{Allocation, ProgramRegister, Set, SetOp};
use crate::remote::ScreenStill;
use crate::scene::LOCAL;

/// A pages screen's *Next* button: the next book's screen.
pub const NEXT: ButtonId = ButtonId(0);
/// A pages screen's *Pause menu* button.
pub const PAUSE: ButtonId = ButtonId(1);
/// A pages screen's *Resume* button.
pub const RESUME: ButtonId = ButtonId(2);

/// The heading of the screen of the page carried.
pub const CARRIED: &str = "Page carried";
/// The line of the page carried's screen when none is.
pub const NOTHING_CARRIED: &str = "No page";
/// The first line of a book's screen when pages are in it.
pub const RETURNED: &str = "Pages returned:";
/// The one line of a book's screen when no pages are in it.
pub const NONE_RETURNED: &str = "No pages returned yet";

/// The most pages of a book a screen lists.
pub const MAX_BOOK_PAGES: usize = LIST_LINES - 1;

/// The actions of a pages screen, with or without *Next*.
fn actions(next: bool) -> Vec<(ButtonId, &'static str)> {
    let mut out = vec![(PAUSE, "Pause menu"), (RESUME, "Resume")];
    if next {
        out.insert(0, (NEXT, "Next"));
    }
    out
}

fn list(heading: &str, lines: &[&str], next: bool) -> ListScreen {
    let actions: Vec<&str> = actions(next).into_iter().map(|(_, a)| a).collect();
    ListScreen::new(heading, lines, &actions)
}

/// The screen of the page carried: `page`, or none; `next` if a book's screen follows.
pub fn carried_screen(page: Option<&str>, next: bool) -> ListScreen {
    list(CARRIED, &[page.unwrap_or(NOTHING_CARRIED)], next)
}

/// The screen of `book` with the pages `returned` in it; `next` if another book's
/// screen follows.
///
/// # Panics
///
/// If more than [`MAX_BOOK_PAGES`] are returned.
pub fn book_screen(book: &Book, returned: &[&BookPage], next: bool) -> ListScreen {
    assert!(returned.len() <= MAX_BOOK_PAGES, "too many pages");
    let mut lines = vec![if returned.is_empty() {
        NONE_RETURNED
    } else {
        RETURNED
    }];
    lines.extend(returned.iter().map(|p| p.name.as_str()));
    list(&book.name, &lines, next)
}

/// One pages screen: its looks, and how its chain picks among them.
pub struct PagesScreen {
    /// The screen's place: 0 the page carried, then the books.
    pub index: usize,
    /// The looks, each a scene of the screen's ID with its one still, and the still.
    pub looks: Vec<(Scene, ScreenStill)>,
    /// The variable read.
    variable: VariableId,
    /// The bits of the variable that matter, or `None` for all of them.
    mask: Option<u16>,
    /// The value of those bits that shows each look but the last, which any other
    /// value shows.
    values: Vec<u16>,
}

impl PagesScreen {
    /// The scene of the screen's chain, as the chain sees it: no still and no
    /// buttons.
    pub fn chain_scene(&self) -> Scene {
        Scene {
            id: SceneId::pages(self.index),
            still: ld_ir::MediaRef {
                hash: ld_ir::ContentHash([0; 32]),
                kind: ld_ir::MediaKind::Still,
            },
            variants: Vec::new(),
            on_enter: Vec::new(),
            buttons: Vec::new(),
            source_size: SCREEN_SIZE,
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        }
    }

    /// The commands of the screen's chain: the variable's bits into `g1`, then a
    /// jump to the look of their value, the scene's menus counted from 1 in the order
    /// of [`looks`](Self::looks).
    pub fn chain(&self, allocation: &Allocation) -> Vec<Command> {
        let scratch = ProgramRegister::Scratch.gprm();
        let field = allocation
            .field(self.variable)
            .expect("the allocation has every variable of a valid disc");
        let mut out: Vec<Command> = match self.mask {
            None => field.isolate(scratch),
            Some(mask) => vec![
                Set::register(scratch, SetOp::Mov, field.gprm),
                Set::constant(scratch, SetOp::And, mask << field.offset),
            ],
        }
        .into_iter()
        .map(Command::Set)
        .collect();
        let jump = |look: usize| {
            Command::JumpMenu(MenuRef {
                titleset: LOCAL,
                menu: u32::try_from(look).expect("few looks"),
            })
        };
        for (value, look) in self.values.iter().zip(1..) {
            out.push(Command::If {
                test: Test {
                    gprm: scratch,
                    compare: Comparison::Eq,
                    value: value << field.offset,
                },
                then: 1,
            });
            out.push(jump(look));
        }
        out.push(jump(self.looks.len()));
        out
    }
}

/// The scene of a look of pages screen `index`, showing `screen`.
fn look(index: usize, screen: ListScreen, next: bool) -> (Scene, ScreenStill) {
    let buttons = screen
        .action_rects()
        .into_iter()
        .zip(actions(next))
        .map(|(rect, (id, _)): (SourceRect, _)| Button {
            id,
            rect,
            action: Action::go_to(match id {
                NEXT => SceneId::pages(index + 1),
                PAUSE => SceneId::PAUSE_MENU,
                _ => SceneId::DISPATCHER,
            }),
            hint: ButtonHint::Other,
            when: None,
        })
        .collect();
    let still = screen.still();
    let scene = Scene {
        id: SceneId::pages(index),
        still,
        variants: Vec::new(),
        on_enter: Vec::new(),
        buttons,
        source_size: SCREEN_SIZE,
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    };
    let still = ScreenStill {
        still,
        screen: screen.into(),
    };
    (scene, still)
}

/// The pages screens of `pages`: the page carried's, then each book's.
///
/// # Panics
///
/// If a book has more than [`MAX_BOOK_PAGES`] pages, or a name is too wide for the
/// screen.
pub fn screens(pages: &Pages) -> Vec<PagesScreen> {
    let next = !pages.books.is_empty();
    let mut looks: Vec<_> = pages
        .pages
        .iter()
        .map(|p| look(0, carried_screen(Some(&p.name), next), next))
        .collect();
    looks.push(look(0, carried_screen(None, next), next));
    let mut out = vec![PagesScreen {
        index: 0,
        looks,
        variable: pages.carried,
        mask: None,
        values: pages.pages.iter().map(|p| p.value).collect(),
    }];

    for (n, book) in pages.books.iter().enumerate() {
        let index = n + 1;
        let next = index < pages.books.len();
        let count = book.pages.len();
        assert!(count <= MAX_BOOK_PAGES, "{}: too many pages", book.name);
        // Every set of the book's pages, the empty set last.
        let sets: Vec<u32> = (1u32..1 << count).chain([0]).collect();
        let pages_in = |set: u32| -> Vec<&BookPage> {
            let has = |i: usize| set & 1 << i != 0;
            (0..count)
                .filter(|&i| has(i))
                .map(|i| &book.pages[i])
                .collect()
        };
        let looks = sets
            .iter()
            .map(|&set| look(index, book_screen(book, &pages_in(set), next), next))
            .collect();
        let bits = |set: u32| pages_in(set).iter().fold(0, |bits, p| bits | p.mask);
        out.push(PagesScreen {
            index,
            looks,
            variable: book.variable,
            mask: Some(bits((1 << count) - 1)),
            values: sets[..sets.len() - 1].iter().map(|&s| bits(s)).collect(),
        });
    }
    out
}

#[cfg(test)]
mod tests;
