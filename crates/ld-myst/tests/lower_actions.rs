//! Lowering the hotspots of a synthetic stack that change state: each kind of effect,
//! the `INIT` and `EXIT` scripts, the hotspots left for puzzles, and reachability that
//! follows the effects. The stack is read as Myst Island, so that the catalogue gives
//! its variables' ranges and lives and its age handlers are known.

use std::io::Cursor as Bytes;

use ld_ir::{AtEnd, Button, Comparison, Condition, Disc, Effect, Scene, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{Lowering, NavGraph, Stack, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes.
const TOGGLE_VARIABLE: u16 = 0;
const SET_VARIABLE: u16 = 1;
const TAKE_PAGE: u16 = 3;
const CHANGE_CARD: u16 = 34;
const CHANGE_STACK: u16 = 40;

// Catalogue numbers of Myst Island.
const CABIN_SWITCH: u16 = 2;
const DOCK_SWITCH: u16 = 4;
const BRIDGE: u16 = 12;
const DOCK_VAULT: u16 = 41;
const MATCH: u16 = 70;
const SCRATCH: u16 = 105;
const ENDING: u16 = 106;
const RED_LIBRARY_PAGE: u16 = 102;
const RED_FIREPLACE_PAGE: u16 = 25;
const GREEN_BOOK_SEEN: u16 = 302;
const HELD_PAGE: u16 = 1000;
const RED_PAGES: u16 = 1001;

/// The handler word of a hotspot script entry calls the age handler of that number.
const FIREPLACE_BUTTON: u16 = 103;
const JOURNAL_PAGE_BACK: u16 = 101;
const UNKNOWN_HANDLER: u16 = 250;

const ENABLED: u16 = 2;

fn var(n: u16) -> VariableId {
    VariableId(n.into())
}

fn scratch(card: u32) -> VariableId {
    VariableId(card << 16 | u32::from(SCRATCH))
}

fn eq(n: VariableId, value: u16) -> Condition {
    Condition::equals(n, value)
}

fn rect(i: i16) -> [i16; 4] {
    [i, 0, i + 1, 1]
}

/// A switch on `variable` whose branches are the scripts given.
fn switch(variable: u16, branches: &[Vec<u16>]) -> Vec<u16> {
    branches
        .iter()
        .fold(SwitchPayload::new(variable), |p, b| p.sub(5, b))
        .words()
}

fn change_card(card: u16) -> Vec<u16> {
    script(&[(CHANGE_CARD, 0, &[card, 0])])
}

/// Seven cards, read as Myst Island:
///
/// - 1, the start: toggles the cabin switch; goes to 3 only while it is on, to 6 only
///   while the bridge is up (which nothing raises), and to 2; and has a fireplace button
///   (a puzzle), a link to another age, an unknown handler and a hover area.
/// - 2, a library shelf: the red library and fireplace pages, taken and put back; the red book
///   (handler 115) by the ending, going to the cover 4 or the losing card 5; and a
///   door on the card's scratch value, which its `INIT` shuts.
/// - 3, the dock: the dock switch with the vault (handlers 113, 114), the white page
///   in the vault, a way out through handler 198; its `EXIT` marks the green book seen.
/// - 4, the cover: goes to 1 or 2 by whether the green book was seen, and to 1
///   dropping the match (handler 169), which nothing reads; its `EXIT` marks the red
///   book complete once its five pages are in (handler 300).
/// - 5, the losing card, and 6, behind the bridge, go to 1.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(8, 6, &[7; 3 * 8 * 6]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    let mut card =
        |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>, exit: Option<Vec<u8>>| {
            let view = CardBuilder::new()
                .image(101)
                .references(
                    id,
                    0,
                    if init.is_some() { id } else { 0 },
                    if exit.is_some() { id } else { 0 },
                )
                .build();
            let mut a = std::mem::take(&mut archive)
                .resource(*b"VIEW", id, None, &view)
                .resource(*b"RLST", id, None, &hotspots.build());
            if let Some(init) = init {
                a = a.resource(*b"INIT", id, None, &init);
            }
            if let Some(exit) = exit {
                a = a.resource(*b"EXIT", id, None, &exit);
            }
            archive = a;
        };
    card(
        1,
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                rect(0),
                0,
                &script(&[(TOGGLE_VARIABLE, CABIN_SWITCH, &[])]),
            )
            .hotspot(
                7,
                ENABLED,
                rect(1),
                0,
                &switch(CABIN_SWITCH, &[vec![0], change_card(3)]),
            )
            .hotspot(
                7,
                ENABLED,
                rect(2),
                0,
                &switch(BRIDGE, &[vec![0], change_card(6)]),
            )
            .go_to(0, rect(3), 2)
            .hotspot(
                5,
                ENABLED,
                rect(4),
                0,
                &script(&[(FIREPLACE_BUTTON, 0, &[])]),
            )
            .hotspot(
                5,
                ENABLED,
                rect(5),
                0,
                &script(&[(CHANGE_STACK, 0, &[1, 4034, 0])]),
            )
            .hotspot(
                5,
                ENABLED,
                rect(6),
                0,
                &script(&[(UNKNOWN_HANDLER, 0, &[])]),
            )
            .hotspot(
                5,
                ENABLED,
                rect(7),
                0,
                &script(&[(JOURNAL_PAGE_BACK, 0, &[])]),
            ),
        None,
        None,
    );
    let book = script(&[(115, 100, &[5, 4, 2])]);
    card(
        2,
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                rect(0),
                0,
                &script(&[(TAKE_PAGE, RED_LIBRARY_PAGE, &[801])]),
            )
            .hotspot(
                7,
                ENABLED,
                rect(1),
                0,
                &switch(
                    ENDING,
                    &[book.clone(), book.clone(), book.clone(), book, vec![0]],
                ),
            )
            .go_to(0, rect(2), 1)
            .hotspot(
                5,
                ENABLED,
                rect(4),
                0,
                &script(&[(TAKE_PAGE, RED_FIREPLACE_PAGE, &[801])]),
            )
            .hotspot(
                7,
                ENABLED,
                rect(3),
                0,
                &switch(
                    SCRATCH,
                    &[script(&[(SET_VARIABLE, SCRATCH, &[1])]), change_card(1)],
                ),
            ),
        Some(
            CardScriptBuilder::new()
                .entry(0, SET_VARIABLE, SCRATCH, &[0], None)
                .build(),
        ),
        None,
    );
    let vault = |handler: u16| script(&[(TOGGLE_VARIABLE, DOCK_SWITCH, &[]), (handler, 0, &[])]);
    card(
        3,
        HotspotListBuilder::new()
            .hotspot(
                7,
                ENABLED,
                rect(0),
                0,
                &switch(DOCK_SWITCH, &[vault(114), vault(113)]),
            )
            .hotspot(
                5,
                ENABLED,
                rect(1),
                0,
                &script(&[(TAKE_PAGE, DOCK_VAULT, &[803])]),
            )
            .hotspot(
                5,
                ENABLED,
                rect(2),
                0,
                &script(&[(198, 0, &[]), (CHANGE_CARD, 0, &[1, 0])]),
            ),
        None,
        Some(
            CardScriptBuilder::new()
                .entry(0, SET_VARIABLE, GREEN_BOOK_SEEN, &[1], Some(1))
                .build(),
        ),
    );
    card(
        4,
        HotspotListBuilder::new()
            .hotspot(
                7,
                ENABLED,
                rect(0),
                0,
                &switch(GREEN_BOOK_SEEN, &[change_card(1), change_card(2)]),
            )
            .hotspot(
                5,
                ENABLED,
                rect(1),
                0,
                &script(&[(169, 0, &[]), (CHANGE_CARD, 0, &[1, 0])]),
            ),
        None,
        Some(
            CardScriptBuilder::new()
                .entry(0, 300, 100, &[], Some(2))
                .build(),
        ),
    );
    for id in [5, 6] {
        card(
            id,
            HotspotListBuilder::new().go_to(0, rect(0), 1),
            None,
            None,
        );
    }
    Archive::open(Bytes::new(archive.build())).unwrap()
}

fn lower() -> Lowering {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, 1).unwrap();
    lower_stack_with_state(&stack, &graph, &mut archive).unwrap()
}

fn scene(disc: &Disc, id: u32) -> &Scene {
    disc.scene(SceneId(id)).unwrap()
}

/// The buttons of hotspot `index` of a scene.
fn of(scene: &Scene, index: u32) -> Vec<&Button> {
    scene
        .buttons
        .iter()
        .filter(|b| b.id.0 % 100 == index)
        .collect()
}

/// The button of hotspot `index` with these effects.
fn with<'a>(scene: &'a Scene, index: u32, effects: &[Effect]) -> &'a Button {
    of(scene, index)
        .into_iter()
        .find(|b| b.action.effects == effects)
        .unwrap_or_else(|| panic!("no button of hotspot {index} with {effects:?}"))
}

#[test]
fn the_disc_is_valid() {
    assert_eq!(lower().disc.validate(), Ok(()));
}

#[test]
fn a_toggle_flips_its_variable_and_shows_the_scene_again() {
    let disc = lower().disc;
    let toggle = with(
        scene(&disc, 1),
        0,
        &[Effect::Toggle {
            variable: var(CABIN_SWITCH),
        }],
    );
    assert_eq!(toggle.action.go_to, None);
    assert_eq!(toggle.when, None);
    assert_eq!(toggle.hint, ld_ir::ButtonHint::Use);
}

#[test]
fn reachability_follows_the_effects() {
    let disc = lower().disc;
    // Card 3 is behind the cabin switch, which a button flips.
    let to_dock = of(scene(&disc, 1), 1);
    assert_eq!(to_dock.len(), 1);
    assert_eq!(to_dock[0].action.go_to, Some(SceneId(3)));
    assert_eq!(to_dock[0].when, Some(eq(var(CABIN_SWITCH), 1)));
    // Card 6 is behind the bridge, which nothing raises.
    assert!(disc.scene(SceneId(6)).is_none());
}

#[test]
fn a_switch_branch_that_sets_a_variable_and_the_init_script_that_resets_it() {
    let disc = lower().disc;
    let shelf = scene(&disc, 2);
    let door = scratch(2);
    assert_eq!(
        shelf.on_enter,
        [Effect::Set {
            variable: door,
            value: 0
        }]
    );
    let open = with(
        shelf,
        4,
        &[Effect::Set {
            variable: door,
            value: 1,
        }],
    );
    assert_eq!((open.action.go_to, &open.when), (None, &Some(eq(door, 0))));
    let through = with(shelf, 4, &[]);
    assert_eq!(through.action.go_to, Some(SceneId(1)));
    assert_eq!(through.when, Some(eq(door, 1)));
}

#[test]
fn a_page_is_taken_while_it_is_there_and_put_back_while_it_is_held() {
    let disc = lower().disc;
    let shelf = scene(&disc, 2);
    let take = with(
        shelf,
        0,
        &[Effect::Set {
            variable: var(HELD_PAGE),
            value: 7,
        }],
    );
    let back = with(
        shelf,
        0,
        &[Effect::Set {
            variable: var(HELD_PAGE),
            value: 0,
        }],
    );
    let held = |page| move |v: VariableId| if v == var(HELD_PAGE) { page } else { 0 };
    assert!(take.shown_in(&held(0)) && !take.shown_in(&held(7)));
    assert!(back.shown_in(&held(7)) && !back.shown_in(&held(0)));
    assert!(!take.shown_in(&|v| if v == var(RED_PAGES) { 1 } else { 0 }));
}

#[test]
fn a_page_put_in_its_book_sets_its_bit_and_the_fireplace_page_loses() {
    let disc = lower().disc;
    let shelf = scene(&disc, 2);
    let second = with(
        shelf,
        1,
        &[
            Effect::Add {
                variable: var(RED_PAGES),
                amount: 2,
                at_end: AtEnd::Clamp,
            },
            Effect::Set {
                variable: var(HELD_PAGE),
                value: 0,
            },
        ],
    );
    assert_eq!(second.action.go_to, Some(SceneId(4)));
    let state = |held, ending| {
        move |v: VariableId| match v {
            v if v == var(HELD_PAGE) => held,
            v if v == var(ENDING) => ending,
            _ => 0,
        }
    };
    assert!(second.shown_in(&state(8, 0)));
    assert!(!second.shown_in(&state(8, 4)) && !second.shown_in(&state(9, 0)));
    let to = |held| {
        of(shelf, 1)
            .into_iter()
            .filter(|b| b.shown_in(&state(held, 0)))
            .map(|b| b.action.go_to)
            .collect::<Vec<_>>()
    };
    assert_eq!(to(12), [Some(SceneId(5))]);
    assert_eq!(to(0), [Some(SceneId(4))]);
    assert_eq!(to(3), [Some(SceneId(4))]);
}

#[test]
fn the_dock_switch_opens_the_vault_only_with_the_seven_others_on() {
    let disc = lower().disc;
    let dock = scene(&disc, 3);
    let toggle = Effect::Toggle {
        variable: var(DOCK_SWITCH),
    };
    let set_vault = |value| Effect::Set {
        variable: var(DOCK_VAULT),
        value,
    };
    let open = with(dock, 0, &[toggle, set_vault(2)]);
    let all_on = |v: VariableId| match v.0 {
        2..=9 => 1,
        _ => 0,
    };
    assert!(open.shown_in(&all_on));
    assert!(!open.shown_in(&|v| if v == var(CABIN_SWITCH) { 0 } else { all_on(v) }));
    assert!(!open.shown_in(&|v| if v == var(HELD_PAGE) { 13 } else { all_on(v) }));
    let plain = with(dock, 0, &[toggle]);
    assert!(plain.shown_in(&|_| 0) && !plain.shown_in(&all_on));
    // The white page in the open vault.
    let take = with(
        dock,
        1,
        &[
            set_vault(1),
            Effect::Set {
                variable: var(HELD_PAGE),
                value: 13,
            },
        ],
    );
    assert_eq!(take.when, Some(eq(var(DOCK_VAULT), 2)));
}

#[test]
fn leaving_the_dock_shuts_the_vault_and_runs_the_exit_script() {
    let disc = lower().disc;
    let dock = scene(&disc, 3);
    let seen = Effect::Set {
        variable: var(GREEN_BOOK_SEEN),
        value: 1,
    };
    let shut = with(
        dock,
        2,
        &[
            Effect::Set {
                variable: var(DOCK_SWITCH),
                value: 1,
            },
            Effect::Set {
                variable: var(DOCK_VAULT),
                value: 0,
            },
            seen,
        ],
    );
    assert_eq!(shut.action.go_to, Some(SceneId(1)));
    assert_eq!(
        shut.when,
        Some(Condition::Compare {
            variable: var(DOCK_VAULT),
            op: Comparison::Ne,
            value: 0
        })
    );
    assert_eq!(with(dock, 2, &[seen]).when, Some(eq(var(DOCK_VAULT), 0)));
    // The vault is the dock's own: it is shut on entering the dock.
    let vault = disc.variable(var(DOCK_VAULT)).unwrap();
    assert_eq!(vault.life, ld_ir::Life::Local(vec![SceneId(3)]));
}

#[test]
fn leaving_the_cover_completes_a_book_with_its_five_pages() {
    let disc = lower().disc;
    let cover = scene(&disc, 4);
    let complete = Effect::Add {
        variable: var(RED_PAGES),
        amount: 64,
        at_end: AtEnd::Clamp,
    };
    let five = Condition::Or(vec![eq(var(RED_PAGES), 31), eq(var(RED_PAGES), 63)]);
    for index in [0, 1] {
        let buttons = of(cover, index);
        let completing: Vec<_> = buttons
            .iter()
            .filter(|b| b.action.effects.contains(&complete))
            .collect();
        assert!(!completing.is_empty(), "hotspot {index}");
        for b in &buttons {
            let pages = |red| {
                move |v: VariableId| {
                    if v == var(RED_PAGES) {
                        red
                    } else {
                        u16::from(v == var(GREEN_BOOK_SEEN) && b.action.go_to == Some(SceneId(2)))
                    }
                }
            };
            let completes = b.action.effects.contains(&complete);
            for red in [0, 30, 31, 63, 95, 127] {
                let shown = b.shown_in(&pages(red));
                if completes {
                    assert_eq!(shown, five.holds(&|_| red), "{red}");
                } else if shown {
                    assert!(!five.holds(&|_| red), "{red}");
                }
            }
        }
    }
}

#[test]
fn effects_on_state_that_nothing_reads_are_left_out() {
    let disc = lower().disc;
    let cover = scene(&disc, 4);
    assert_eq!(with(cover, 1, &[]).action.go_to, Some(SceneId(1)));
    assert!(disc.variable(var(MATCH)).is_none());
}

#[test]
fn hotspots_of_puzzles_links_and_unknown_handlers_are_left_and_reported() {
    let lowering = lower();
    let start = scene(&lowering.disc, 1);
    for index in 4..=7 {
        assert!(of(start, index).is_empty(), "hotspot {index}");
    }
    let state = lowering.report.state.unwrap();
    let left: Vec<(&str, usize)> = state.actions_left.into_iter().collect();
    assert_eq!(
        left,
        [
            ("fireplace grid", 1),
            ("library journals", 1),
            ("links to other ages", 1)
        ]
    );
    assert_eq!(state.actions_unknown, 1);
    // The toggle, the two pages, the book, the door, the dock switch, the vault, the
    // way out of the dock and the match.
    assert_eq!(state.actions_lowered, 9);
}
