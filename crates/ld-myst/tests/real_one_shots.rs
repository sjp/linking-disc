//! Lowers the whole game from the archives extracted from the real source disc and checks
//! that every one-shot movie a hotspot plays is played by a button, and every story
//! movie where the game plays it, by the lowering reports, and that where a button became copies, one for each set of clips, the copies
//! do what it did and are never shown together, that every card that starts music cues it,
//! and that still looks hold the background sound. The archives are not in the repository,
//! so the test is ignored by default; run it with
//! `cargo test --release -p ld-myst --test real_one_shots -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_ir::{Button, Condition, Disc, VariableId};
use ld_mohawk::Archive;
use ld_myst::{Age, BUTTON_ID_STEP, NavGraph, Stack, lower_game, start_card};

/// The ages in the order the build lowers them, Myst Island first.
const AGES: [&str; 6] = ["myst", "stone", "mechan", "selen", "channel", "dunny"];

/// The one-shot movies the game plays from a hotspot, by archive: rides, doors,
/// stairs, bridges, the clock tower's gears and the rest; and the two fires of
/// Selenitic, which loop.
const PLAYED: [(&str, &[&str]); 5] = [
    (
        "myst",
        &[
            "myst/cl1wg1",
            "myst/cl1wg2",
            "myst/cl1wg3",
            "myst/cl1wggat",
            "myst/cl1wlfch",
            "myst/fpin",
            "myst/fpout",
            "myst/gears",
            "myst/libdown",
            "myst/libtwirl",
            "myst/libtwist",
            "myst/libup",
            "myst/lstrsdwn",
            "myst/lstrsup",
            "myst/vltblnk",
            "myst/vltmntn",
            "myst/vltmrkr",
            "myst/vltwater",
        ],
    ),
    (
        "channel",
        &[
            "channel/bridge",
            "channel/pipebrid",
            "channel/templalt",
            "channel/v19ndoor",
            "channel/welev1dn",
            "channel/welev1up",
            "channel/welev2dn",
            "channel/welev2up",
            "channel/welev3dn",
            "channel/welev3up",
        ],
    ),
    ("selen", &["selen/calnorth", "selen/calsouth"]),
    (
        "stone",
        &[
            "stone/bkroom",
            "stone/key",
            "stone/keychest",
            "stone/keydry",
            "stone/ligspig",
            "stone/openloc",
            "stone/sirsdsk",
            "stone/tunadown",
            "stone/tunaup",
            "stone/tuncdown",
            "stone/tuncup",
        ],
    ),
    (
        "mechan",
        &[
            "mech/a_snake",
            "mech/ewindow",
            "mech/hcelev",
            "mech/hhstairs",
            "mech/sstairs",
        ],
    ),
];

/// An archive from the first extract stage output under `work/` that has it.
fn archive(name: &str) -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join(format!("files/{name}.dat")))
        .find(|p| p.is_file())
}

/// Whether `condition` holds, if the values `value` knows settle it.
fn holds(condition: &Condition, value: &BTreeMap<VariableId, u16>) -> bool {
    condition.holds(&|id| value.get(&id).copied().unwrap_or(0))
}

/// Checks that the buttons of one hotspot that do the same are never shown together:
/// over every combination of the values their conditions read, at most one is.
fn never_together(disc: &Disc, scene: ld_ir::SceneId, copies: &[&Button]) {
    let mut read = BTreeSet::new();
    for b in copies {
        if let Some(c) = &b.when {
            c.variables(&mut read);
        }
    }
    let dims: Vec<(VariableId, u16)> = read
        .iter()
        .map(|&id| (id, disc.variable(id).unwrap().values))
        .collect();
    let total: usize = dims.iter().map(|&(_, v)| usize::from(v)).product();
    assert!(total <= 1 << 20, "{scene}: {total} combinations");
    let mut row = vec![0u16; dims.len()];
    for _ in 0..total {
        let value: BTreeMap<VariableId, u16> = dims
            .iter()
            .zip(&row)
            .map(|(&(id, _), &v)| (id, v))
            .collect();
        let shown = copies
            .iter()
            .filter(|b| b.when.as_ref().is_none_or(|c| holds(c, &value)))
            .count();
        assert!(
            shown <= 1,
            "{scene}: {shown} copies of {} shown",
            copies[0].id
        );
        for k in (0..row.len()).rev() {
            row[k] += 1;
            if row[k] < dims[k].1 {
                break;
            }
            row[k] = 0;
        }
    }
}

/// The story movies, by archive: the brothers' messages and endings, Atrus's green
/// book and the imager's recording; Channelwood's monitor and hologram; Atrus in D'ni.
const STORY: [(&str, &[&str]); 3] = [
    (
        "myst",
        &[
            "myst/aextra",
            "myst/alose",
            "myst/apage0",
            "myst/apage1",
            "myst/apage2",
            "myst/apage3",
            "myst/apage4",
            "myst/apage5",
            "myst/atrusbk1",
            "myst/atrusbk2",
            "myst/sextra",
            "myst/slose",
            "myst/spage0",
            "myst/spage1",
            "myst/spage2",
            "myst/spage3",
            "myst/spage4",
            "myst/spage5",
            "myst/vltatrus",
        ],
    ),
    (
        "channel",
        &[
            "channel/holoalgh",
            "channel/holoamth",
            "channel/holoasir",
            "channel/holosmsg",
            "channel/monalgh",
            "channel/monamth",
            "channel/monasirs",
            "channel/monsmsg",
        ],
    ),
    (
        "dunny",
        &[
            "dunny/atr1nopg",
            "dunny/atr1page",
            "dunny/atrus2",
            "dunny/atrwrite",
        ],
    ),
];

/// Checks that every movie `expected` lists for each archive is played, by the reports
/// of `game`, and returns how many.
fn played(game: &ld_myst::Game, expected: &[(&str, &[&str])]) -> usize {
    let mut count = 0;
    for lowering in &game.ages {
        let report = &lowering.report;
        let movies = &report.state.as_ref().unwrap().movies;
        println!("{}: {movies:?}", report.stack);
        let listed = expected
            .iter()
            .find(|(stack, _)| *stack == report.stack)
            .map_or(&[][..], |(_, m)| m);
        for movie in listed {
            assert!(movies.contains_key(*movie), "{movie} is not played");
            count += 1;
        }
    }
    count
}

/// The whole game lowered from the extracted archives, if they are there.
fn lowered() -> Option<ld_myst::Game> {
    let mut paths = Vec::new();
    for name in AGES {
        let Some(path) = archive(name) else {
            eprintln!("skipped: no extracted {name}.dat under work/extract");
            return None;
        };
        paths.push(path);
    }
    let mut archives: Vec<_> = paths
        .iter()
        .map(|p| Archive::open(BufReader::new(File::open(p).unwrap())).unwrap())
        .collect();
    let stacks: Vec<Stack> = AGES
        .iter()
        .zip(&mut archives)
        .map(|(name, a)| Stack::read(name, a).unwrap())
        .collect();
    let graphs: Vec<NavGraph> = stacks
        .iter()
        .map(|s| NavGraph::build(s, start_card(&s.name).unwrap()).unwrap())
        .collect();
    let mut ages: Vec<_> = stacks
        .iter()
        .zip(&graphs)
        .zip(&mut archives)
        .map(|((stack, graph), archive)| Age {
            stack,
            graph,
            archive,
        })
        .collect();
    let game = lower_game(&mut ages).unwrap();
    assert_eq!(game.disc.validate(), Ok(()));
    Some(game)
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_story_movie_is_played() {
    let Some(game) = lowered() else {
        return;
    };
    assert_eq!(played(&game, &STORY), 31);
}

/// The movies that loop on their cards, by archive: the gulls, the boiler's fire and
/// gauge, the imager's water and the water seen on the way to it, the butterflies (on
/// arrival), Channelwood's windmills and pipes, Selenitic's fountain and fires, Atrus
/// seen from afar; and the scrubbed and simulated movies, as clips of their redesigns.
const LOOPS: [(&str, &[&str]); 6] = [
    (
        "myst",
        &[
            "myst/birds1",
            "myst/birds2",
            "myst/birds3",
            "myst/cabfire",
            "myst/cabfirfr",
            "myst/gar4wbf2",
            "myst/vlt1watr",
            "myst/vlt2watr",
            "myst/vlt3watr",
            "myst/vlt4watr",
            "myst/vlt5watr",
            "myst/vltwater",
        ],
    ),
    (
        "channel",
        &[
            "channel/ph1naxl",
            "channel/ph1nup",
            "channel/ph1nupax",
            "channel/ph2naxl",
            "channel/ph4nwmil",
            "channel/ph5nup",
            "channel/sirdskwm",
            "channel/sirwmill",
            "channel/v43ewmil",
            "channel/v44ewmil",
            "channel/v45ewmil",
            "channel/v8nwmil",
            "channel/vh12nwm",
            "channel/vh8ewmil",
            "channel/vs1dwmil",
            "channel2/wmill10n",
            "channel2/wmill11n",
            "channel2/wmill14n",
            "channel2/wmill17n",
            "channel2/wmill19n",
            "channel2/wmill20n",
            "channel2/wmill22n",
            "channel2/wmill24n",
            "channel2/wmill28n",
            "channel2/wmill29n",
            "channel2/wmill30n",
            "channel2/wmill31n",
            "channel2/wmill32n",
            "channel2/wmill34n",
            "channel2/wmill35n",
            "channel2/wmill36n",
            "channel2/wmill38n",
            "channel2/wmill39n",
            "channel2/wmill40n",
            "channel2/wmill45n",
            "channel2/wmill47n",
            "channel2/wmill8n",
        ],
    ),
    (
        "selen",
        &["selen/calnorth", "selen/calsouth", "selen/fountn"],
    ),
    (
        "stone",
        &[
            "stone/achholo",
            "stone/generatr",
            "stone/sirsphee",
            "stone/sirsphww",
        ],
    ),
    (
        "mechan",
        &[
            "mech/birdcrnk",
            "mech/hcgears",
            "mech/holoon",
            "mech/lwrgear2",
            "mech/s_bird",
        ],
    ),
    (
        "dunny",
        &[
            "dunny/atrleft",
            "dunny/atrmid",
            "dunny/atrmidc",
            "dunny/atrmidc2",
            "dunny/atrmidfa",
            "dunny/atrrocks",
        ],
    ),
];

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_loop_and_continuous_movie_is_played() {
    let Some(game) = lowered() else {
        return;
    };
    assert_eq!(played(&game, &LOOPS), 67);
    // The brothers' messages loop on their books, by the pages in them: seven looks of
    // one still, each with its own motion.
    let book = game
        .disc
        .scenes
        .iter()
        .find(|s| s.id.0 & 0xFFFF == 4363)
        .unwrap();
    let motions: BTreeSet<_> = std::iter::once(&book.motion)
        .chain(book.variants.iter().map(|v| &v.motion))
        .map(|m| m.as_ref().map(|c| c.media.hash))
        .collect();
    assert_eq!(motions.len(), 7);
    assert!(motions.iter().all(Option::is_some));
    assert!(book.clips.is_empty());
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_one_shot_movie_is_played_by_its_hotspot() {
    let Some(game) = lowered() else {
        return;
    };
    // Every one-shot movie is played, by the reports.
    assert_eq!(played(&game, &PLAYED), 46);

    // The copies of a button do what it did, and are never shown together.
    for scene in &game.disc.scenes {
        let mut by_what: BTreeMap<_, Vec<&Button>> = BTreeMap::new();
        for b in &scene.buttons {
            let what = (
                b.id.0 % BUTTON_ID_STEP,
                (b.rect.left, b.rect.top, b.rect.right, b.rect.bottom),
                format!("{:?} {:?}", b.action.effects, b.action.go_to),
            );
            by_what.entry(what).or_default().push(b);
        }
        for copies in by_what.values() {
            if copies.len() > 1 && copies.iter().any(|b| !b.action.clips.is_empty()) {
                never_together(&game.disc, scene.id, copies);
            }
        }
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn every_maze_movie_the_engine_plays_is_played_by_the_cockpit() {
    let Some(game) = lowered() else {
        return;
    };
    let selen = game
        .ages
        .iter()
        .find(|l| l.report.stack == "selen")
        .unwrap();
    let movies = &selen.report.state.as_ref().unwrap().movies;
    let maze: Vec<&String> = movies
        .keys()
        .filter(|m| {
            ["selen/forw", "selen/back", "selen/left", "selen/right"]
                .iter()
                .any(|p| m.starts_with(p))
        })
        .collect();
    // Of the 36 the engine's table plays 33: no move back ends lit along passages f,
    // l or r.
    assert_eq!(maze.len(), 33, "{maze:?}");
    for unplayed in ["selen/backf1", "selen/backl1", "selen/backr1"] {
        assert!(!movies.contains_key(unplayed), "{unplayed}");
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn clicks_play_their_sounds() {
    let Some(game) = lowered() else {
        return;
    };
    // Every age with sounds on its clicks plays them; none is left out.
    for lowering in &game.ages {
        let state = lowering.report.state.as_ref().unwrap();
        eprintln!(
            "{}: {} buttons play their clicks' sounds, {} left out",
            lowering.report.stack, state.click_sounds, state.click_sounds_left
        );
        if lowering.report.stack != "dunny" {
            assert!(state.click_sounds > 0, "{}", lowering.report.stack);
        }
        assert_eq!(state.click_sounds_left, 0, "{}", lowering.report.stack);
    }
    let sources: BTreeMap<_, _> = game.ages.iter().flat_map(|a| &a.clips).collect();
    let scene = |id: u32| game.disc.scene(ld_ir::SceneId(id)).unwrap();
    let hotspot = |id: u32, hotspot: u32| {
        scene(id)
            .buttons
            .iter()
            .filter(move |b| b.id.0 % BUTTON_ID_STEP == hotspot)
    };
    // The clock tower's button raises the gears with its handler's sound mixed into
    // their movie, and a press that changes nothing plays its click alone.
    assert!(hotspot(4006, 0).any(|b| {
        let source = sources[&b.action.clips[0].media.hash];
        source.movie.as_deref() == Some("myst/gears") && !source.mixed.is_empty()
    }));
    assert!(hotspot(4006, 0).any(|b| {
        b.action.effects.is_empty()
            && b.action.clips.len() == 1
            && sources[&b.action.clips[0].media.hash].movie.is_none()
    }));
    // A switch sounds over its new position; the maze runner's buttons click before
    // the move's movies, and its forward button with the light off only sounds.
    assert!(hotspot(4018, 3).all(|b| !b.action.clips.is_empty()));
    assert!(hotspot(1191, 4).any(|b| {
        b.action.effects.is_empty() && b.action.go_to.is_none() && b.action.clips.len() == 2
    }));
    assert!(hotspot(1191, 4).any(|b| {
        let first = sources[&b.action.clips[0].media.hash];
        !b.action.effects.is_empty() && first.movie.is_none() && b.action.clips.len() >= 2
    }));
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn cards_that_start_music_play_its_cue() {
    let Some(game) = lowered() else {
        return;
    };
    let mut music = BTreeSet::new();
    let mut cued_cards = BTreeSet::new();
    for scene in &game.disc.scenes {
        for cue in scene.cues() {
            if cue.music != 0 {
                let clip = cue.clip.expect("a cue of music has its clip");
                assert!(clip.millis >= 1000, "{}", scene.id);
                music.insert(cue.music);
                cued_cards.insert(scene.id.0 & 0xffff);
            } else {
                assert!(cue.clip.is_none(), "{}", scene.id);
            }
        }
    }
    for lowering in &game.ages {
        let state = lowering.report.state.as_ref().unwrap();
        eprintln!(
            "{}: {} looks start music",
            lowering.report.stack, state.cues
        );
    }
    eprintln!(
        "{} pieces of music, {} cards: {cued_cards:?}",
        music.len(),
        cued_cards.len()
    );
    // One variable holds the music playing, a value for each piece and one for none.
    let variable = game
        .disc
        .variables
        .iter()
        .find(|v| v.id == VariableId(0xFFFF))
        .unwrap();
    assert_eq!(usize::from(variable.values), music.len() + 1);
    // Every card that starts music by its sound field has a cue: the Mechanical age's
    // middle, Stoneship's compass rooms with the power on, the clock tower with the
    // gears up, the ending in D'ni, and the other 49.
    for card in [
        6119, 6123, 6175, 2099, 2111, 4113, 4304, 4676, 5038, 1060, 3333,
    ] {
        assert!(cued_cards.contains(&card), "{card}");
    }
    assert_eq!(cued_cards.len(), 60);
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn still_looks_hold_the_background_sound_play_arrives_with() {
    let Some(game) = lowered() else {
        return;
    };
    for lowering in &game.ages {
        let state = lowering.report.state.as_ref().unwrap();
        let mut still = 0;
        for scene in &lowering.disc.scenes {
            let looks = std::iter::once((scene.motion, scene.sound))
                .chain(scene.variants.iter().map(|v| (v.motion, v.sound)));
            for (motion, sound) in looks {
                let Some(sound) = sound else {
                    still += usize::from(motion.is_none());
                    continue;
                };
                // A look in motion holds nothing; every sound held has its source.
                assert!(motion.is_none(), "{}", scene.id);
                still += 1;
                let source = &lowering.sounds[&sound.media.hash];
                assert_eq!(sound.millis, ld_myst::HELD_MILLIS);
                assert_eq!(source.stack, lowering.report.stack);
                assert!(source.from_millis == 0 || source.from_millis == ld_myst::CUE_MILLIS);
            }
            // The maze runner's cockpit stops the sound.
            if lowering.report.stack == "selen" && scene.id.0 & 0xffff == 1191 {
                assert_eq!(scene.sounds().count(), 0, "{}", scene.id);
            }
        }
        eprintln!(
            "{}: {} of {still} still looks hold a sound, {} sounds",
            lowering.report.stack,
            state.held_sounds,
            lowering.sounds.len()
        );
        // Channelwood never stops its sound: every still look holds one.
        if lowering.report.stack == "channel" {
            assert_eq!(state.held_sounds, still);
        }
    }
}
