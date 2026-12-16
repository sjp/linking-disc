//! The synthetic game disc played through by a key script, as the real game's
//! walkthrough is: its Myst Island and Stoneship lowered with state into one disc,
//! compiled and played by `ld-vm`. The link to Stoneship does nothing until the lever
//! floats the ship; at Stoneship's arrival the code the pause menu shows, typed on the
//! title menu's keypad after starting again, brings play back there with the ship
//! afloat, and play carries on home to the dock. The keys are found by goals, then
//! replayed as one script on the disc compiled for each standard. On the way, the movie
//! of the card after the first plays through, and the card with the loop shows it.

mod common;

use std::io::Cursor;

use common::{Player, play_script};
use ld_compile::Limits;
use ld_ir::{Disc, SceneId, VariableId, VideoStandard};
use ld_mohawk::Archive;
use ld_myst::{Age, NavGraph, Stack, lower_game, start_card};
use ld_testkit::game::{
    LEVER_CARD, LEVER_HOTSPOT, LINK_CARD, MOVIES, SHIP_AFLOAT, START_CARD, STONESHIP_ARRIVAL,
    myst_archive, stone_archive,
};

/// The link's hotspot on the link card, and on Stoneship's second card, after their one
/// go-to record each.
const LINK: u32 = 1;

fn disc() -> Disc {
    let mut a = Archive::open(Cursor::new(myst_archive())).unwrap();
    let mut b = Archive::open(Cursor::new(stone_archive())).unwrap();
    let myst = Stack::read("myst", &mut a).unwrap();
    let stone = Stack::read("stone", &mut b).unwrap();
    let myst_graph = NavGraph::build(&myst, start_card("myst").unwrap()).unwrap();
    let stone_graph = NavGraph::build(&stone, start_card("stone").unwrap()).unwrap();
    let mut ages = [
        Age {
            stack: &myst,
            graph: &myst_graph,
            archive: &mut a,
        },
        Age {
            stack: &stone,
            graph: &stone_graph,
            archive: &mut b,
        },
    ];
    lower_game(&mut ages).unwrap().disc
}

#[test]
fn the_synthetic_game_is_played_through_with_a_save_code_on_the_way() {
    let disc = disc();
    let afloat = VariableId(SHIP_AFLOAT.into());
    let mut p = Player::new(disc.clone(), &Limits::NATIVE);
    assert_eq!(p.scene(), SceneId(START_CARD.into()));
    // Forward, the next card plays its movie, then shows its look.
    let (clip_card, loop_card) = (MOVIES[0].0, MOVIES[1].0);
    p.use_hotspot(0);
    assert_eq!(p.scene(), SceneId(clip_card.into()));
    assert!(p.plays_clips());
    p.wait();
    assert_eq!(p.scene(), SceneId(clip_card.into()));
    assert!(!p.plays_clips());
    // The card with the loop shows it moving, with its buttons.
    p.walk_to(SceneId(loop_card.into()));
    let menu = p.program.menu(p.state.menu).unwrap();
    assert!(menu.still.is_some() && menu.clips.len() == 1 && !menu.buttons.is_empty());
    // The link does nothing while the ship is down.
    p.walk_to(SceneId(LINK_CARD.into()));
    assert!(!p.shows(LINK));
    // The lever floats the ship, and the link to Stoneship works.
    p.walk_to(SceneId(LEVER_CARD.into()));
    p.use_hotspot(LEVER_HOTSPOT.into());
    assert_eq!(p.value(afloat.0), 1);
    p.walk_to(SceneId(LINK_CARD.into()));
    p.use_hotspot(LINK);
    assert_eq!(p.scene(), SceneId(STONESHIP_ARRIVAL.into()));
    // A code shown at Stoneship and typed in after starting again.
    assert_eq!(p.save_code_round_trip(), SceneId(STONESHIP_ARRIVAL.into()));
    assert_eq!(p.value(afloat.0), 1);
    // On home to the dock.
    p.walk_to(SceneId(u32::from(STONESHIP_ARRIVAL) + 1));
    p.use_hotspot(LINK);
    assert_eq!(p.scene(), SceneId(START_CARD.into()));
    let script = p.replays();

    for standard in VideoStandard::ALL {
        let (scene, values) = play_script(&disc, &Limits::NATIVE, standard, &script, &[afloat]);
        assert_eq!(scene, SceneId(START_CARD.into()), "{standard}");
        assert_eq!(values, [1], "{standard}");
    }
}
