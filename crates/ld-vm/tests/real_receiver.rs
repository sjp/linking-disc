//! Selenitic's sound receiver, from the archive extracted from the real source disc,
//! lowered with state, compiled and played by `ld-vm`: each source's button shows its
//! card, lit; the arrows step the source's angle through its stops and round, the angles
//! kept between the sources' cards and set back once the receiver is left; and for each
//! source, with its emitter off neither arrow is ever lit, and with it on the arrow
//! pointing towards the engine's angle is lit within the band around it and both arrows
//! at the angle itself, every angle showing its own digits. The emitters are switched
//! on by the buttons that set them, found in the disc, not written down. The archive is
//! not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_receiver -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::{ContentHash, Effect, SceneId, SourceRect, VariableId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, Still, lower_stack_with_state, start_card};

/// `selen.dat` from the first extract stage output under `work/` that has one.
fn selen_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/selen.dat"))
        .find(|p| p.is_file())
}

/// Where Selenitic's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 3 << 16;

/// The emitter each source carries, in the engine's order of sources (the water, the
/// volcano, the clock, the crystals and the wind), and the angle the engine holds for
/// it, in tenths of a degree.
const SOURCE_EMITTER: [u16; 5] = [3, 1, 2, 4, 0];
const TARGETS: [u16; 5] = [1534, 1303, 556, 150, 2122];
/// The angles of the sources, kept as a stop of each source's, and the stops.
const ANGLES: [u16; 5] = [1102, 1103, 1104, 1105, 1106];
const STOPS: u16 = 39;

/// The receiver, and the cards of the sources after the first, which the lowering adds.
const RECEIVER: SceneId = SceneId(1245);
const SOURCE_CARDS: [SceneId; 5] = [
    RECEIVER,
    SceneId(12451),
    SceneId(12452),
    SceneId(12453),
    SceneId(12454),
];

/// The receiver's hotspots: the arrows, the source buttons by the engine's order of
/// sources, and the way back.
const RIGHT: u32 = 0;
const LEFT: u32 = 1;
const SOURCE_BUTTONS: [u32; 5] = [7, 6, 5, 4, 3];
const BACK: u32 = 14;

/// The image of the arrows lit near the angle, and where the arrows are.
const NEAR: u16 = 1093;
const RIGHT_RECT: SourceRect = SourceRect {
    left: 195,
    top: 181,
    right: 228,
    bottom: 219,
};
const LEFT_RECT: SourceRect = SourceRect {
    left: 157,
    top: 181,
    right: 190,
    bottom: 219,
};

/// Selenitic lowered with state, compiled and started, and how each still is made, or
/// `None` without the archive.
fn player() -> Option<(Player, BTreeMap<ContentHash, Still>)> {
    let Some(path) = selen_archive() else {
        eprintln!("skipped: no extracted selen.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("selen", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("selen").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    Some((Player::new(lowering.disc, &Limits::NATIVE), lowering.stills))
}

fn variable(number: u16) -> u32 {
    AGE | u32::from(number)
}

/// The angle of a source's stop: every ten degrees, the engine's angle and the ends of
/// the band 49 tenths either side.
fn angle(source: usize, stop: u16) -> u16 {
    let target = TARGETS[source];
    let mut stops: Vec<u16> = (0..36).map(|n| n * 100).collect();
    stops.extend([target - 49, target, target + 49]);
    stops.sort_unstable();
    stops[usize::from(stop)]
}

impl Player {
    fn angles(&self) -> [u16; 5] {
        ANGLES.map(|a| self.value(variable(a)))
    }

    /// The still shown.
    fn still(&self) -> ContentHash {
        let scene = self.disc.scene(self.scene()).unwrap();
        scene.still_in(&|id: VariableId| self.value(id.0)).hash
    }

    /// Whether the right and the left arrows are lit near the engine's angle.
    fn lit(&self, stills: &BTreeMap<ContentHash, Still>) -> (bool, bool) {
        let layers: Vec<(u16, SourceRect)> = stills
            .get(&self.still())
            .map(|s| s.layers.iter().map(|l| (l.image.id, l.at)).collect())
            .unwrap_or_default();
        let near = |r| layers.contains(&(NEAR, r));
        (near(RIGHT_RECT), near(LEFT_RECT))
    }

    /// Shows a source's card from another of the receiver's.
    fn show_source(&mut self, source: usize) {
        if self.scene() != SOURCE_CARDS[source] {
            self.use_hotspot(SOURCE_BUTTONS[source]);
        }
        assert_eq!(self.scene(), SOURCE_CARDS[source]);
    }

    /// Switches an emitter on, with a button that sets it, wherever it is.
    fn switch_on(&mut self, emitter: u16) {
        let id = VariableId(variable(emitter));
        let sets = |e: &Effect| match *e {
            Effect::Set { variable, value } => variable == id && value == 1,
            Effect::Toggle { variable } => variable == id,
            _ => false,
        };
        let scenes: Vec<SceneId> = self
            .disc
            .scenes
            .iter()
            .filter(|s| s.buttons.iter().any(|b| b.action.effects.iter().any(sets)))
            .map(|s| s.id)
            .collect();
        assert!(!scenes.is_empty(), "no button sets emitter {emitter}");
        // Never stepping the receiver's angles on the way, whose stops would multiply
        // the states searched.
        let keep: Vec<u32> = std::iter::once(emitter)
            .chain(ANGLES)
            .map(variable)
            .collect();
        for scene in scenes {
            if self.value(variable(emitter)) == 1 {
                return;
            }
            if self.try_ride_keeping(scene, &keep) {
                self.try_use_where(|b| b.action.effects.iter().any(sets));
            }
        }
        assert_eq!(self.value(variable(emitter)), 1, "emitter {emitter}");
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_sources_keep_their_angles_on_the_receiver_s_cards() {
    let Some((mut p, _)) = player() else { return };
    let menus = p
        .program
        .menus()
        .filter(|(_, m)| SOURCE_CARDS.contains(&m.scene))
        .count();
    println!("{menus} menus for the receiver's cards");
    for card in SOURCE_CARDS {
        let looks = p.disc.scene(card).unwrap().variants.len() + 1;
        println!("{card}: {looks} looks");
        assert!((STOPS as usize..=STOPS as usize + 4).contains(&looks));
    }
    p.walk_to(RECEIVER);
    assert_eq!(p.angles(), [0; 5]);
    p.use_hotspot(RIGHT);
    p.use_hotspot(RIGHT);
    p.show_source(3);
    p.use_hotspot(LEFT);
    assert_eq!(p.angles(), [2, 0, 0, STOPS - 1, 0]);
    p.show_source(0);
    assert_eq!(p.angles(), [2, 0, 0, STOPS - 1, 0]);
    p.use_hotspot(BACK);
    p.walk_to(RECEIVER);
    assert_eq!(p.angles(), [0; 5], "the angles start again");
    p.replays();
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn each_engine_angle_is_recognised_only_with_its_emitter_on() {
    let Some((mut p, stills)) = player() else {
        return;
    };
    for on in [false, true] {
        if on {
            for emitter in SOURCE_EMITTER {
                p.switch_on(emitter);
            }
        }
        p.walk_to(RECEIVER);
        for source in 0..5 {
            p.show_source(source);
            let mut recognised = Vec::new();
            let mut looks = BTreeSet::new();
            for stop in 0..STOPS {
                assert_eq!(p.value(variable(ANGLES[source])), stop);
                let at = angle(source, stop);
                looks.insert(p.still());
                let target = TARGETS[source];
                let (right, left) = p.lit(&stills);
                let near = at.abs_diff(target) < 50;
                assert_eq!(right, on && near && at <= target, "{source} {at}");
                assert_eq!(left, on && near && at >= target, "{source} {at}");
                if right && left {
                    recognised.push(at);
                }
                p.use_hotspot(RIGHT);
            }
            assert_eq!(p.value(variable(ANGLES[source])), 0, "round to 0");
            assert_eq!(looks.len(), usize::from(STOPS), "a look per angle");
            let expected = if on {
                vec![TARGETS[source]]
            } else {
                Vec::new()
            };
            assert_eq!(recognised, expected, "source {source}");
        }
        println!("emitters on: {on}: {} keys", p.keys.len());
    }
    p.replays();
}
