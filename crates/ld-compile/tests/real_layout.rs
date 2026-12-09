//! Lays out every scene of Myst Island, from the archive extracted from the real source
//! disc, and prints how many links it took and in how many scenes a turn is one press of
//! its arrow away from the default button; and lays out the scenes of the lowering
//! with state that have buttons that change state and stay on the scene, and prints
//! how often those buttons take the place of a turn. The archive is not in the
//! repository, so the tests are ignored by default; run them with
//! `cargo test -p ld-compile --test real_layout -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::{Adjacency, AdjacencyOverrides, Direction, layout, layout_disc};
use ld_ir::{ButtonHint, Scene};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack, lower_stack_with_state, start_card};

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_myst_island_scene_is_laid_out() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let disc = lower_stack(&stack, &graph, &mut archive).unwrap().disc;

    let layouts = layout_disc(&disc, &AdjacencyOverrides::default()).unwrap();
    let mut links = 0;
    let mut forward_defaults = 0;
    for scene in &disc.scenes {
        let a = &layouts[&scene.id];
        assert!(a.is_strongly_connected(), "{}", scene.id);
        links += a
            .links
            .keys()
            .flat_map(|&b| Direction::ALL.map(|d| a.neighbour(b, d)))
            .flatten()
            .count();
        let default = scene.buttons.iter().find(|b| b.id == a.default).unwrap();
        forward_defaults += usize::from(default.hint == ButtonHint::Forward);
    }
    let buttons: usize = disc.scenes.iter().map(|s| s.buttons.len()).sum();
    println!(
        "scenes: {}, buttons: {buttons}, links: {links}, forward defaults: {forward_defaults}",
        disc.scenes.len()
    );
    for (key, hint) in [
        (Direction::Left, ButtonHint::Left),
        (Direction::Right, ButtonHint::Right),
    ] {
        let (with, one_press, is_default) = turns_one_press(&disc.scenes, &layouts, key, hint);
        println!(
            "scenes with a turn {key} button: {with}; {key} from the default selects one \
             in {one_press}, and the default is one in {is_default}"
        );
    }
}

/// Of `scenes` that have a button with `hint`: how many there are, in how many `key`
/// from the default button selects such a button, and in how many the default button
/// is one.
fn turns_one_press(
    scenes: &[Scene],
    layouts: &std::collections::BTreeMap<ld_ir::SceneId, Adjacency>,
    key: Direction,
    hint: ButtonHint,
) -> (usize, usize, usize) {
    let (mut with, mut one_press, mut is_default) = (0, 0, 0);
    for scene in scenes {
        if !scene.buttons.iter().any(|b| b.hint == hint) {
            continue;
        }
        with += 1;
        let a = &layouts[&scene.id];
        let is_turn = |id| {
            scene
                .buttons
                .iter()
                .any(|b| Some(b.id) == id && b.hint == hint)
        };
        one_press += usize::from(is_turn(a.neighbour(a.default, key)));
        is_default += usize::from(is_turn(Some(a.default)));
    }
    (with, one_press, is_default)
}

/// The hints of the default button and of the buttons Left and Right go to from it.
fn from_default(scene: &Scene, a: &Adjacency) -> [Option<ButtonHint>; 3] {
    let hint = |id| scene.buttons.iter().find(|b| b.id == id).map(|b| b.hint);
    [
        hint(a.default),
        a.neighbour(a.default, Direction::Left).and_then(hint),
        a.neighbour(a.default, Direction::Right).and_then(hint),
    ]
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn buttons_that_stay_on_their_scene_are_laid_out() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let disc = lower_stack_with_state(&stack, &graph, &mut archive)
        .unwrap()
        .disc;

    // Each scene with such a button, with the buttons shown at the start of a new game,
    // against the same scene without those buttons.
    let initial = |id| disc.variable(id).unwrap().initial;
    let (mut scenes, mut defaults, mut turns) = (0, 0, 0);
    for scene in &disc.scenes {
        let mut shown = scene.clone();
        shown.buttons.retain(|b| b.shown_in(&initial));
        if !shown.buttons.iter().any(|b| b.action.go_to.is_none()) {
            continue;
        }
        scenes += 1;
        let a = layout(&shown).unwrap();
        assert!(a.is_strongly_connected(), "{}", scene.id);
        let mut moves = shown.clone();
        moves.buttons.retain(|b| b.action.go_to.is_some());
        let [default, left, right] = from_default(&shown, &a);
        defaults += usize::from(default == Some(ButtonHint::Use));
        if !moves.buttons.is_empty() {
            let [_, was_left, was_right] = from_default(&moves, &layout(&moves).unwrap());
            turns += usize::from(
                (was_left == Some(ButtonHint::Left) && left != was_left)
                    || (was_right == Some(ButtonHint::Right) && right != was_right),
            );
        }
    }
    println!(
        "scenes with buttons that stay: {scenes}; such a button is the default in \
         {defaults}, and takes a turn's arrow from the default in {turns}"
    );
}
