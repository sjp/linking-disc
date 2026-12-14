//! Lowers Myst Island with its state from the archive extracted from the real source
//! disc, prints the lowering report and compares each scene's stills with the count of
//! `Variants`. The archive is not in the repository, so the test is ignored by default;
//! run it with
//! `cargo test -p ld-myst --test real_lower_state -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_ir::{Effect, Problem, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, Variants, lower_stack_with_state, start_card};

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
fn myst_island_lowers_with_its_state() {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();

    print!("{}", lowering.report.to_json().to_pretty_string());
    println!("distinct stills: {}", lowering.stills.len());

    // Stills per card, against the count's upper bound.
    let mut counted: BTreeMap<u16, u128> = Variants::count(&stack)
        .cards
        .iter()
        .map(|c| (c.card, c.stills))
        .collect();
    // The close-ups of the cabin safe's dials, copies of the safe's card that the
    // lowering adds, are bounded by the safe's count.
    for close_up in [41001, 41002, 41003] {
        counted.insert(close_up, counted[&4100]);
    }
    // So are the close-ups of the generator's buttons, by the generator's.
    for close_up in 42970..42980 {
        counted.insert(close_up, counted[&4297]);
    }
    // And the close-ups of the rocket's sliders and the halves of its piano, by the
    // panel's and the piano's.
    for close_up in 45300..45305 {
        counted.insert(close_up, counted[&4530]);
    }
    for half in [45320, 45321] {
        counted.insert(half, counted[&4532]);
    }
    // The close-ups of the observatory's parts draw a part's digits, lit: at most the
    // minute's sixty values.
    for close_up in 45000..45008 {
        counted.insert(close_up, 60);
    }
    // The close-ups of the clock's hands, copies of the shore's card.
    for close_up in [40030, 40031] {
        counted.insert(close_up, counted[&4003]);
    }
    // The close-ups of the fireplace grid's buttons and its two halves, by the grid's.
    for copy in (41620..41668).chain([41680, 41681]) {
        counted.insert(copy, counted[&4162]);
    }
    // The stills of each card, over its scenes: those of the cards zoomed into from
    // several cards, and the hidden copies of a scene split by its state.
    let mut stills_of: BTreeMap<u16, BTreeSet<ld_ir::MediaRef>> = BTreeMap::new();
    for scene in &lowering.disc.scenes {
        let card = (scene.id.0 & 0xFFFF) as u16;
        let stills = stills_of.entry(card).or_default();
        stills.insert(scene.still);
        stills.extend(scene.variants.iter().map(|v| v.still));
    }
    let by_card: BTreeMap<u16, usize> = stills_of.iter().map(|(&c, s)| (c, s.len())).collect();
    let (mut total, mut bound) = (0usize, 0u128);
    for (&card, &stills) in &by_card {
        total += stills;
        bound += counted[&card];
        if stills as u128 != counted[&card] {
            println!("card {card}: {stills} stills, counted {}", counted[&card]);
        }
    }
    println!("lowered cards: {total} stills; counted for them: {bound}");
    for (card, &stills) in &by_card {
        assert!(stills as u128 <= counted[card], "card {card}");
    }

    // The cards lowered, against those of the stateless lowering.
    let stateless: BTreeSet<u16> = graph.reachable.clone();
    let lowered: BTreeSet<u16> = by_card.keys().copied().collect();
    println!(
        "cards only with state: {:?}",
        lowered.difference(&stateless).collect::<Vec<_>>()
    );
    println!(
        "cards only without state: {:?}",
        stateless.difference(&lowered).collect::<Vec<_>>()
    );

    // The dock's marker switch, a step from the start: a button flips it, and the card
    // shows it flipped.
    let dock = lowering.disc.scene(SceneId(4143)).unwrap();
    let initial = |id| lowering.disc.variable(id).unwrap().initial;
    let switch = VariableId(4);
    let flip = dock
        .buttons
        .iter()
        .find(|b| b.action.effects == [Effect::Toggle { variable: switch }] && b.shown_in(&initial))
        .expect("a button that flips the dock switch");
    assert_eq!(flip.action.go_to, None);
    let flipped = |id| if id == switch { 1 } else { initial(id) };
    assert_ne!(dock.still_in(&flipped), dock.still_in(&initial));

    // Scenes may show no button only in states that a hotspot left without a button
    // could leave, which the report lists.
    let waiting = &lowering.report.state.as_ref().unwrap().waiting;
    if let Err(invalid) = lowering.disc.validate() {
        for problem in &invalid.0 {
            println!("{problem}");
            assert!(
                matches!(problem, Problem::NoWayOut { scene, .. } if waiting.contains(scene)),
                "{problem}"
            );
        }
    }
}
