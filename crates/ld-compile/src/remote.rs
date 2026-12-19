//! The menus of the remote's keys on a disc with state: the title menu, the pause menu,
//! and the scene dispatcher that takes the pause menu's *Resume* back to the game.
//!
//! The two menus are text screens ([`TextScreen`]), compiled as scenes of their own
//! with the IDs kept for screens ([`SceneId::TITLE_MENU`], [`SceneId::PAUSE_MENU`]):
//!
//! - the title menu, which the Title key shows: *New game*, which gives every register
//!   of the game state its initial value and enters the entry scene, and *Enter code*;
//! - the pause menu, which the Menu key shows: *Resume*, which goes to the dispatcher,
//!   then *Get save code* and *Journal and pages*.
//!
//! On a disc with save codes, *Enter code* shows the keypad a code is typed on
//! ([`enter_code`](crate::enter_code)), and *Get save code* shows the code of the state
//! play is in, one symbol per screen ([`show_code`](crate::show_code)). On a disc with
//! pages, *Journal and pages* shows the page carried and the pages in each book
//! ([`pages`](crate::pages)). Without them, these items show their menu again.
//!
//! Each scene's look menus store the scene's number (its place among the disc's scenes,
//! counted from 1) in the scene register, `g0`, so the register always holds the scene
//! play was last shown in. The DVD has no jump to a menu named by a register, so the
//! dispatcher is a compare tree on `g0`: one dispatcher in each titleset, after its
//! menus, with one case per scene of the titleset, `if g0 == n` and a link to the
//! scene's [resume menu](crate::scene::SceneMenus::resume). Scenes are placed in
//! order, so each titleset holds a run of numbers, and the dispatcher of the titleset
//! of the pause menu goes on, after its own scenes, with a case per other titleset,
//! `if g0 <= last`, that jumps to that titleset's dispatcher. The last case of each
//! has no test. A case within a titleset is one instruction; a jump to another titleset
//! takes two or four, so one dispatcher per titleset costs one such jump per titleset,
//! where one central dispatcher would cost one per scene of the other titlesets.

use ld_ir::{
    Action, Button, ButtonHint, ButtonId, Comparison, Disc, MediaRef, Scene, SceneId, SourceRect,
};
use ld_media::{SCREEN_SIZE, Screen, TextScreen};
use serde::Serialize;

use crate::limits::{Limits, menu_commands};
use crate::program::{Command, CompileError, Menu, MenuRef, Pgc, Test};
use crate::registers::ProgramRegister;

/// The title menu's *New game* button.
pub const NEW_GAME: ButtonId = ButtonId(0);
/// The title menu's *Enter code* button.
pub const ENTER_CODE: ButtonId = ButtonId(1);
/// The pause menu's *Resume* button.
pub const RESUME: ButtonId = ButtonId(0);
/// The pause menu's *Get save code* button.
pub const GET_SAVE_CODE: ButtonId = ButtonId(1);
/// The pause menu's *Journal and pages* button.
pub const JOURNAL: ButtonId = ButtonId(2);

/// The title menu's screen.
pub fn title_screen() -> TextScreen {
    TextScreen::new("Linking Disc", &["New game", "Enter code"])
}

/// The pause menu's screen.
pub fn pause_screen() -> TextScreen {
    TextScreen::new("Paused", &["Resume", "Get save code", "Journal and pages"])
}

/// A still of the disc's own: a screen, and the media reference its picture has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ScreenStill {
    /// The reference the menus showing it use.
    pub still: MediaRef,
    /// The screen.
    pub screen: Screen,
}

/// The scene of the screen `screen`, with ID `id`: one button per item, from the top
/// down, each going to its target in `targets` (none shows the screen again).
fn screen_scene(id: SceneId, screen: &TextScreen, targets: &[Option<SceneId>]) -> Scene {
    let buttons = screen
        .item_rects()
        .into_iter()
        .zip(targets)
        .zip(0..)
        .map(|((rect, &go_to), n): ((SourceRect, _), u32)| Button {
            id: ButtonId(n),
            rect,
            action: Action {
                effects: Vec::new(),
                go_to,
                clips: Vec::new(),
            },
            hint: ButtonHint::Other,
            when: None,
        })
        .collect();
    Scene {
        id,
        still: screen.still(),
        variants: Vec::new(),
        on_enter: Vec::new(),
        buttons,
        source_size: SCREEN_SIZE,
        clips: Vec::new(),
        motion: None,
        cue: None,
        sound: None,
    }
}

/// The title and pause menus of `disc`, as scenes, and their stills. With
/// `save_codes`, *Enter code* goes to the keypad ([`enter_code`](crate::enter_code))
/// and *Get save code* to the chain of the code's first symbol
/// ([`show_code`](crate::show_code)); if the disc has pages, *Journal and pages* goes
/// to the screen of the page carried ([`pages`](crate::pages)).
pub fn screens(disc: &Disc, save_codes: bool) -> ([Scene; 2], Vec<ScreenStill>) {
    let title = title_screen();
    let pause = pause_screen();
    let code = save_codes.then(|| SceneId::save_code(0));
    let keypad = save_codes.then(|| SceneId::keypad(0));
    let pages = disc.pages.as_ref().map(|_| SceneId::pages(0));
    let scenes = [
        screen_scene(SceneId::TITLE_MENU, &title, &[Some(disc.entry), keypad]),
        screen_scene(
            SceneId::PAUSE_MENU,
            &pause,
            &[Some(SceneId::DISPATCHER), code, pages],
        ),
    ];
    let stills = [title, pause]
        .into_iter()
        .zip(&scenes)
        .map(|(screen, scene)| ScreenStill {
            still: scene.still,
            screen: screen.into(),
        })
        .collect();
    (scenes, stills)
}

/// A scene the dispatcher goes back to: its number, and its resume menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resumable {
    /// The number the scene's menus store in `g0`.
    pub number: u16,
    /// The menu that shows the scene again.
    pub at: MenuRef,
}

/// The chains of the dispatcher of each titleset, by titleset: none for a titleset
/// without scenes. `resumable` are the disc's scenes in number order, `sizes` the
/// number of menus of each titleset before its dispatcher, and `home` the titleset of
/// the pause menu, whose dispatcher is the one *Resume* goes to.
pub fn dispatchers(
    resumable: &[Resumable],
    sizes: &[usize],
    home: u32,
    limits: &Limits,
) -> Result<Vec<Vec<Menu>>, CompileError> {
    let scene = ProgramRegister::Scene.gprm();
    let first = |t: u32| MenuRef {
        titleset: t,
        menu: u32::try_from(sizes[t as usize - 1] + 1).expect("few menus"),
    };
    let case = |compare, value, to| {
        vec![
            Command::If {
                test: Test {
                    gprm: scene,
                    compare,
                    value,
                },
                then: 1,
            },
            Command::JumpMenu(to),
        ]
    };
    let titlesets = u32::try_from(sizes.len()).expect("few titlesets");
    let mut out = Vec::new();
    for t in 1..=titlesets {
        let own = resumable.iter().filter(|r| r.at.titleset == t);
        let mut items: Vec<Vec<Command>> =
            own.map(|r| case(Comparison::Eq, r.number, r.at)).collect();
        if t == home {
            for u in (1..=titlesets).filter(|&u| u != home) {
                let last = resumable
                    .iter()
                    .filter(|r| r.at.titleset == u)
                    .map(|r| r.number)
                    .max();
                if let Some(last) = last {
                    items.push(case(Comparison::Le, last, first(u)));
                }
            }
        }
        if let Some(last) = items.last_mut() {
            last.remove(0);
        }
        out.push(pack(items, first(t), limits)?);
    }
    Ok(out)
}

/// A chain of commands only of the dispatcher.
fn chain(pre: Vec<Command>) -> Menu {
    Menu {
        scene: SceneId::DISPATCHER,
        still: None,
        default_button: 0,
        buttons: Vec::new(),
        pre,
        post: Vec::new(),
        clips: Vec::new(),
        sound: None,
    }
}

/// Puts the cases `items` in chains from the menu `first` on, as many in each as fit,
/// each chain but the last ending with a jump to the next.
fn pack(
    items: Vec<Vec<Command>>,
    first: MenuRef,
    limits: &Limits,
) -> Result<Vec<Menu>, CompileError> {
    let mut chains: Vec<Vec<Command>> = Vec::new();
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let at = |n: usize| MenuRef {
        titleset: first.titleset,
        menu: first.menu + u32::try_from(n).expect("few chains"),
    };
    let cost =
        |n: usize, pre: &[Command]| menu_commands(&chain(pre.to_vec()), at(n), limits.authoring);
    let mut current: Vec<Command> = Vec::new();
    let count = items.len();
    for (i, item) in items.into_iter().enumerate() {
        let last = i + 1 == count;
        loop {
            let n = chains.len();
            let mut candidate = current.clone();
            candidate.extend(item.iter().copied());
            if !last {
                candidate.push(Command::JumpMenu(at(n + 1)));
            }
            let commands = cost(n, &candidate);
            if commands <= limits.commands_per_pgc {
                current.extend(item.iter().copied());
                break;
            }
            if current.is_empty() {
                return Err(CompileError::TooManyCommands {
                    pgc: Pgc::Menu(SceneId::DISPATCHER),
                    commands,
                    max: limits.commands_per_pgc,
                });
            }
            current.push(Command::JumpMenu(at(n + 1)));
            chains.push(std::mem::take(&mut current));
        }
    }
    chains.push(current);
    Ok(chains.into_iter().map(chain).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(titleset: u32, menu: u32) -> MenuRef {
        MenuRef { titleset, menu }
    }

    fn case(compare: Comparison, value: u16, to: MenuRef) -> [Command; 2] {
        [
            Command::If {
                test: Test {
                    gprm: 0,
                    compare,
                    value,
                },
                then: 1,
            },
            Command::JumpMenu(to),
        ]
    }

    #[test]
    fn each_titleset_dispatches_its_own_scenes_and_home_routes_to_the_others() {
        // Scenes 1 and 2 in titleset 1, 3 to 5 in titleset 2 with the pause menu.
        let resumable = [
            (1, at(1, 1)),
            (2, at(1, 3)),
            (3, at(2, 1)),
            (4, at(2, 2)),
            (5, at(2, 4)),
        ]
        .map(|(number, at)| Resumable { number, at });
        let chains = dispatchers(&resumable, &[4, 6], 2, &Limits::NATIVE).unwrap();
        assert_eq!(chains.len(), 2);
        assert_eq!(chains[0].len(), 1);
        let mut one = case(Comparison::Eq, 1, at(1, 1)).to_vec();
        one.push(Command::JumpMenu(at(1, 3)));
        assert_eq!(chains[0][0].pre, one);
        let mut home = Vec::new();
        home.extend(case(Comparison::Eq, 3, at(2, 1)));
        home.extend(case(Comparison::Eq, 4, at(2, 2)));
        home.extend(case(Comparison::Eq, 5, at(2, 4)));
        home.push(Command::JumpMenu(at(1, 5)));
        assert_eq!(chains[1][0].pre, home);
        assert!(
            chains
                .iter()
                .flatten()
                .all(|m| m.scene == SceneId::DISPATCHER)
        );
    }

    #[test]
    fn a_dispatcher_too_long_for_one_chain_goes_on_in_the_next() {
        let resumable: Vec<Resumable> = (1..=300)
            .map(|n| Resumable {
                number: n,
                at: at(1, u32::from(n)),
            })
            .collect();
        let chains = dispatchers(&resumable, &[300], 1, &Limits::NATIVE).unwrap();
        let sizes: Vec<usize> = chains[0].iter().map(|m| m.pre.len()).collect();
        // 127 cases of two commands and a jump to the next chain; then the rest, the
        // last without a test.
        assert_eq!(sizes, [255, 255, 91]);
        assert_eq!(chains[0][0].pre[254], Command::JumpMenu(at(1, 302)));
        assert_eq!(chains[0][2].pre[90], Command::JumpMenu(at(1, 300)));
    }
}
