//! Selenitic's sound receiver on a synthetic stack shaped like the age, lowered with
//! state, compiled and played by `ld-vm` key by key, each sequence then replayed as a
//! script from first play: the receiver's card shows the first source and each source's
//! button shows its own card, lit; the arrows step the angle of the source shown a stop
//! up or down, going round, and each source keeps its angle while play goes between the
//! sources' cards, all starting again at 0 once the receiver is left; the digits show the
//! angle; and for each source, with its emitter on, the arrow pointing towards the
//! engine's angle is lit within the band around it and both arrows at the angle itself,
//! and with its emitter off neither ever is.

mod common;

use std::collections::BTreeMap;
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::{ContentHash, SceneId, SourceRect, VariableId};
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, Still, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

// Opcodes.
const TOGGLE_VARIABLE: u16 = 0;
const SIGMA_LIGHT: u16 = 14;

/// Where Selenitic's own variables are on a disc: the age's place among the save
/// code's checkpoints, times 65,536.
const AGE: u32 = 3 << 16;

/// The emitters, by catalogue number: the wind, the volcano, the clock, the water and
/// the crystals.
const EMITTERS: [u16; 5] = [0, 1, 2, 3, 4];
/// The emitter each source carries, in the engine's order of sources.
const SOURCE_EMITTER: [u16; 5] = [3, 1, 2, 4, 0];
/// The angle the engine holds for each source, in tenths of a degree.
const TARGETS: [u16; 5] = [1534, 1303, 556, 150, 2122];
/// The angles of the sources, which the disc keeps as a stop of each source's.
const ANGLES: [u16; 5] = [1102, 1103, 1104, 1105, 1106];
/// The stops of each source: every ten degrees, the engine's angle and the ends of the
/// band around it, 49 tenths either side.
const STOPS: u16 = 39;

/// The cards, numbered as in Selenitic: the room with the emitters' switches (which
/// the age has across the island), the way to the receiver, and the receiver; and the
/// cards of the sources after the first, which the lowering adds.
const SWITCHES: u16 = 1243;
const HATCH: u16 = 1244;
const RECEIVER: u16 = 1245;
const SOURCE_CARDS: [u32; 5] = [1245, 12451, 12452, 12453, 12454];

/// The receiver's hotspots: the arrows, the sigma button, the source buttons by the
/// engine's order of sources (from the right), and the way back.
const RIGHT: u32 = 0;
const LEFT: u32 = 1;
const SIGMA: u32 = 2;
const SOURCE_BUTTONS: [u32; 5] = [7, 6, 5, 4, 3];
const BACK: u32 = 14;

/// The images: the card's, a lit source button, the arrows lit while held and lit
/// near the angle, and the digits.
const CARD_IMAGE: u16 = 101;
const LIT_SOURCE: u16 = 1094;
const HELD: u16 = 1095;
const NEAR: u16 = 1093;
const DIGIT_IMAGES: u16 = 1200;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// Where the arrows are on the card.
const RIGHT_RECT: [i16; 4] = [195, 181, 228, 219];
const LEFT_RECT: [i16; 4] = [157, 181, 190, 219];

/// The `n`th hotspot of a card, in a row across the bottom of the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 40 * n, 250, 40 + 40 * n, 280]
}

/// An arrow: a control (kind 11) on its light's variable, drawn by the receiver's
/// entry, with the receiver's handlers.
fn arrow(light: u16, down: u16) -> Vec<u16> {
    let mut words = SwitchPayload::new(0xFFFF)
        .images(light)
        .image(CARD_IMAGE, None)
        .image(HELD, Some(PART))
        .image(NEAR, Some(PART))
        .words();
    words.extend([1, 143, 385, 0, 0, 0, 0, down, 116, 117, 0, 0, 0]);
    words
}

/// The stack, read as Selenitic:
///
/// - 1243: the five emitters' switches (vars 0 to 4, toggled), and on to the receiver.
/// - 1244: to the receiver and back.
/// - 1245, the receiver: the arrows (handlers 103 and 104 down, 116 drag, 117 up; lights
///   vars 18 and 19); the sigma button (handler 102, light var 26); the five source
///   buttons, right to left (handlers 109 to 105, each with its light var 13 to 9 as its
///   variable word, then handler 111); the angle's digits (vars 17 to 14, right to
///   left); and back; `INIT` 203.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", CARD_IMAGE, None, &pict);
    for id in [LIT_SOURCE, HELD, NEAR]
        .into_iter()
        .chain(DIGIT_IMAGES..DIGIT_IMAGES + 10)
    {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 20, &[shade; 3 * 20 * 20]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder, init: Option<Vec<u8>>| {
        let view = CardBuilder::new()
            .image(CARD_IMAGE)
            .references(id, 0, if init.is_some() { id } else { 0 }, 0)
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
        if let Some(init) = init {
            archive = std::mem::take(&mut archive).resource(*b"INIT", id, None, &init);
        }
    };
    let mut switches = HotspotListBuilder::new();
    for (n, emitter) in EMITTERS.into_iter().enumerate() {
        let at = i16::try_from(n).unwrap();
        switches = switches.hotspot(
            5,
            ENABLED,
            rect(at),
            0,
            &script(&[(TOGGLE_VARIABLE, emitter, &[])]),
        );
    }
    card(SWITCHES, switches.go_to(0, rect(5), HATCH), None);
    card(
        HATCH,
        HotspotListBuilder::new()
            .go_to(0, rect(0), RECEIVER)
            .go_to(0, rect(1), SWITCHES),
        None,
    );
    let mut receiver = HotspotListBuilder::new()
        .hotspot(11, ENABLED, RIGHT_RECT, 0, &arrow(18, 103))
        .hotspot(11, ENABLED, LEFT_RECT, 0, &arrow(19, 104))
        .hotspot(
            8,
            ENABLED,
            [234, 291, 294, 320],
            0,
            &SwitchPayload::new(0xFFFF)
                .sub(5, &script(&[(SIGMA_LIGHT, 0, &[1]), (102, 0, &[])]))
                .images(26)
                .image(CARD_IMAGE, None)
                .image(LIT_SOURCE, Some(PART))
                .words(),
        );
    for n in 0..5u16 {
        // From the right: the last source first.
        let source = 4 - n;
        let light = 9 + source;
        let left = 345 - 48 * i16::try_from(n).unwrap();
        receiver = receiver.hotspot(
            8,
            ENABLED | DRAWS_IMAGES,
            [left, 238, left + 33, 271],
            0,
            &SwitchPayload::new(0xFFFF)
                .sub(5, &script(&[(105 + source, light, &[2287]), (111, 0, &[])]))
                .images(light)
                .image(CARD_IMAGE, None)
                .image(LIT_SOURCE, Some(PART))
                .words(),
        );
    }
    receiver = receiver.hotspot(8, 0, [199, 37, 335, 144], 0, &[0xFFFF, 0, 8, 0]);
    receiver = receiver.hotspot(0, 4, [126, 0, 392, 332], 0, &[]);
    for (n, digit) in [17u16, 16, 15, 14].into_iter().enumerate() {
        let left = 344 - 25 * i16::try_from(n).unwrap();
        let images = (DIGIT_IMAGES..DIGIT_IMAGES + 10)
            .fold(SwitchPayload::new(0xFFFF).images(digit), |p, id| {
                p.image(id, Some(PART))
            });
        receiver = receiver.hotspot(
            8,
            DRAWS_IMAGES,
            [left, 185, left + 22, 212],
            0,
            &images.words(),
        );
    }
    receiver = receiver.go_to(0, [0, 0, 544, 20], HATCH);
    card(
        RECEIVER,
        receiver,
        Some(CardScriptBuilder::new().entry(1, 203, 0, &[], None).build()),
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started, and how each still is made.
fn player() -> (Player, BTreeMap<ContentHash, Still>) {
    let mut archive = archive();
    let stack = Stack::read("selen", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, SWITCHES).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    (Player::new(lowering.disc, &Limits::NATIVE), lowering.stills)
}

fn variable(number: u16) -> u32 {
    AGE | u32::from(number)
}

fn at(r: [i16; 4]) -> SourceRect {
    SourceRect {
        left: r[0].into(),
        top: r[1].into(),
        right: r[2].into(),
        bottom: r[3].into(),
    }
}

/// The angle of a source's stop.
fn angle(source: usize, stop: u16) -> u16 {
    let target = TARGETS[source];
    let mut stops: Vec<u16> = (0..36).map(|n| n * 100).collect();
    stops.extend([target - 49, target, target + 49]);
    stops.sort_unstable();
    stops[usize::from(stop)]
}

impl Player {
    /// Shows a source's card from another of the receiver's.
    fn show_source(&mut self, source: usize) {
        if self.scene() != SceneId(SOURCE_CARDS[source]) {
            self.use_hotspot(SOURCE_BUTTONS[source]);
        }
        assert_eq!(self.scene(), SceneId(SOURCE_CARDS[source]));
    }

    fn angles(&self) -> [u16; 5] {
        ANGLES.map(|a| self.value(variable(a)))
    }

    /// The images drawn over the still shown, with where they go.
    fn layers(&self, stills: &BTreeMap<ContentHash, Still>) -> Vec<(u16, SourceRect)> {
        let scene = self.disc.scene(self.scene()).unwrap();
        let still = scene.still_in(&|id: VariableId| self.value(id.0));
        stills
            .get(&still.hash)
            .map(|s| s.layers.iter().map(|l| (l.image.id, l.at)).collect())
            .unwrap_or_default()
    }

    /// Whether the right and the left arrows are lit near the engine's angle.
    fn lit(&self, stills: &BTreeMap<ContentHash, Still>) -> (bool, bool) {
        let layers = self.layers(stills);
        let near = |r| layers.contains(&(NEAR, at(r)));
        (near(RIGHT_RECT), near(LEFT_RECT))
    }

    /// The digits shown, thousands first.
    fn digits(&self, stills: &BTreeMap<ContentHash, Still>) -> Vec<u16> {
        let mut digits: Vec<(i32, u16)> = self
            .layers(stills)
            .into_iter()
            .filter(|(id, r)| (DIGIT_IMAGES..DIGIT_IMAGES + 10).contains(id) && r.top == 185)
            .map(|(id, r)| (r.left, id - DIGIT_IMAGES))
            .collect();
        digits.sort_unstable();
        digits.into_iter().map(|(_, d)| d).collect()
    }

    /// Whether the source buttons are lit, by the engine's order of sources.
    fn sources_lit(&self, stills: &BTreeMap<ContentHash, Still>) -> Vec<bool> {
        let layers = self.layers(stills);
        (0..5)
            .map(|source| {
                let left = 345 - 48 * (4 - source);
                layers.contains(&(LIT_SOURCE, at([left, 238, left + 33, 271])))
            })
            .collect()
    }
}

#[test]
fn each_source_has_its_card_and_keeps_its_angle_while_on_the_receiver() {
    let (mut p, stills) = player();
    p.walk_to(SceneId(RECEIVER.into()));
    assert_eq!(p.angles(), [0; 5]);
    assert_eq!(p.sources_lit(&stills), [true, false, false, false, false]);
    assert_eq!(p.digits(&stills), [0, 0, 0, 0]);
    // The right arrow steps the first source's angle up.
    p.use_hotspot(RIGHT);
    p.use_hotspot(RIGHT);
    assert_eq!((p.scene(), p.angles()), (SceneId(1245), [2, 0, 0, 0, 0]));
    assert_eq!(p.digits(&stills), [0, 2, 0, 0]);
    // A source's button shows its card, where the arrows step its own angle, the left
    // going round from 0 to the last stop.
    p.use_hotspot(SOURCE_BUTTONS[2]);
    assert_eq!(p.scene(), SceneId(SOURCE_CARDS[2]));
    assert_eq!(p.sources_lit(&stills), [false, false, true, false, false]);
    assert_eq!(p.digits(&stills), [0, 0, 0, 0]);
    p.use_hotspot(LEFT);
    assert_eq!(p.angles(), [2, 0, STOPS - 1, 0, 0]);
    assert_eq!(p.digits(&stills), [3, 5, 0, 0]);
    p.use_hotspot(RIGHT);
    p.use_hotspot(RIGHT);
    assert_eq!(p.angles(), [2, 0, 1, 0, 0]);
    // Its own button, and the sigma button, change nothing.
    assert!(!p.shows(SOURCE_BUTTONS[2]));
    assert!(!p.shows(SIGMA));
    // Back on the first source's card, its angle is as it was.
    p.use_hotspot(SOURCE_BUTTONS[0]);
    assert_eq!(p.scene(), SceneId(RECEIVER.into()));
    assert_eq!(p.digits(&stills), [0, 2, 0, 0]);
    // Leaving the receiver sets every angle back to 0.
    p.use_hotspot(BACK);
    p.walk_to(SceneId(RECEIVER.into()));
    assert_eq!(p.angles(), [0; 5]);
    p.replays();
}

#[test]
fn each_engine_angle_is_recognised_only_with_its_emitter_on() {
    let (mut p, stills) = player();
    for on in [false, true] {
        if on {
            p.walk_to(SceneId(SWITCHES.into()));
            for (n, _) in EMITTERS.iter().enumerate() {
                p.use_hotspot(u32::try_from(n).unwrap());
            }
            assert!(EMITTERS.iter().all(|&e| p.value(variable(e)) == 1));
        }
        p.walk_to(SceneId(RECEIVER.into()));
        for source in 0..5 {
            p.show_source(source);
            let mut recognised = Vec::new();
            for stop in 0..STOPS {
                assert_eq!(p.value(variable(ANGLES[source])), stop);
                let at = angle(source, stop);
                let shown = [at / 1000, at / 100 % 10, at / 10 % 10, at % 10];
                assert_eq!(p.digits(&stills), shown, "source {source} at {at}");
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
            let expected = if on {
                vec![TARGETS[source]]
            } else {
                Vec::new()
            };
            assert_eq!(recognised, expected, "source {source}");
        }
    }
    p.replays();
}

#[test]
fn a_source_s_angle_is_recognised_by_its_own_emitter() {
    let (mut p, stills) = player();
    for source in 0..5 {
        // Every emitter on but the source's own: nothing lit at its angle.
        p.walk_to(SceneId(SWITCHES.into()));
        for (n, &emitter) in EMITTERS.iter().enumerate() {
            let wanted = u16::from(emitter != SOURCE_EMITTER[source]);
            if p.value(variable(emitter)) != wanted {
                p.use_hotspot(u32::try_from(n).unwrap());
            }
        }
        p.walk_to(SceneId(RECEIVER.into()));
        p.show_source(source);
        while angle(source, p.value(variable(ANGLES[source]))) != TARGETS[source] {
            p.use_hotspot(RIGHT);
        }
        assert_eq!(p.lit(&stills), (false, false), "source {source}");
    }
    p.replays();
}
