//! The clock tower on a synthetic stack shaped like Myst Island's, lowered with state,
//! compiled and played by `ld-vm` key by key, each sequence then replayed as a script
//! from first play: the wheels step the clock's hour and minute, each then showing its
//! hand's close-up, where the face shows that hand alone and a button steps it again,
//! while the shore shows the face at twelve; the button under the clock raises the
//! bridge only at the engine's time and lowers it at any other;
//! the gears' levers turn the gears, pulled or pulled and held, and the gears open only
//! at the engine's positions, opening the way to the stairs; the weight stops the levers
//! once it is down; and the reset lever puts everything back where it starts.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor as Bytes;

use common::Player;
use ld_compile::Limits;
use ld_ir::{Button, ContentHash, SceneId};
use ld_mohawk::Archive;
use ld_myst::{BUTTON_ID_STEP, NavGraph, Stack, Still, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::script::CardScriptBuilder;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};
use ld_vm::{Key, State};

// Opcodes.
const CHANGE_CARD: u16 = 34;

// Myst Island's age handlers: the clock's button, its wheels' mouse-down, drag and
// mouse-up, the gears' levers and reset lever, and the gears' `INIT` and `EXIT`.
const CLOCK_BUTTON: u16 = 116;
const MINUTE_WHEEL: [u16; 3] = [186, 187, 188];
const HOUR_WHEEL: [u16; 3] = [189, 187, 188];
const LEFT_LEVER: [u16; 3] = [126, 144, 127];
const RIGHT_LEVER: [u16; 3] = [126, 145, 127];
const RESET_LEVER: [u16; 3] = [138, 139, 140];
const GEARS_INIT: u16 = 212;
const GEARS_EXIT: u16 = 302;

// Catalogue numbers of Myst Island: the bridge raised, the wheels' picture, the gears
// open, the clock's time, and the stored state behind them.
const BRIDGE: u32 = 12;
const WHEELS_PICTURE: u16 = 37;
const GEARS_OPEN: u32 = 40;
const TIME: u16 = 43;
const HOUR: u32 = 1111;
const MINUTE: u32 = 1112;
const TOP_GEAR: u32 = 1113;
const MIDDLE_GEAR: u32 = 1114;
const BOTTOM_GEAR: u32 = 1115;
const WEIGHT: u32 = 1116;

/// The engine's answers: two o'clock and forty minutes (the eighth five-minute step),
/// and the gears' positions from the top, 0 being where they start.
const ANSWER_TIME: (u16, u16) = (2, 8);
const ANSWER_GEARS: [u16; 3] = [2, 2, 1];
/// The weight's steps down to the floor.
const WEIGHT_BOTTOM: u16 = 9;

/// The cards, numbered as on Myst Island: the shore before the clock, the wheels, the
/// bridge, the gears, the door to the stairs inside the gears and the stairs. And the
/// hands' close-ups the lowering adds, the hour's and the minute's.
const SHORE: u16 = 4003;
const WHEELS: u16 = 4006;
const BRIDGE_CARD: u16 = 4009;
const GEARS: u16 = 4113;
const DOOR: u16 = 4292;
const STAIRS: u16 = 4286;
const HOUR_CLOSE_UP: u16 = 40030;
const MINUTE_CLOSE_UP: u16 = 40031;

/// The hotspots: the clock's button and wheels, and the gears' levers.
const BUTTON_HOTSPOT: u32 = 0;
const MINUTE_HOTSPOT: u32 = 1;
const HOUR_HOTSPOT: u32 = 2;
const RESET_HOTSPOT: u32 = 1;
const RIGHT_HOTSPOT: u32 = 2;
const LEFT_HOTSPOT: u32 = 3;
/// On a hand's close-up: the way to the wheels, the way to the door made one to the
/// wheels, and the button the lowering adds over the face, which steps the hand.
const TO_WHEELS: u32 = 2;
const OUT: u32 = 3;
const FACE_BUTTON: u32 = 4;

/// The images of the clock's face, one per time, and of the wheels, one per picture.
const FACE_IMAGES: u16 = 1000;
const WHEEL_IMAGES: u16 = 1200;
const GEARS_IMAGES: u16 = 1300;

const ENABLED: u16 = 2;
const DRAWS_IMAGES: u16 = 1;
const PART: [i16; 4] = [0, 0, 20, 20];

/// The `n`th hotspot of a card, in a row across the picture.
fn rect(n: i16) -> [i16; 4] {
    [10 + 60 * n, 100, 60 + 60 * n, 200]
}

/// A control with the handlers (kind 11).
fn control([down, drag, up]: [u16; 3]) -> Vec<u16> {
    vec![
        0xFFFF, 0, 0, 0, 3, 0, 0, 0, 0, 0, 0, down, drag, up, 0, 0, 0,
    ]
}

/// A control with the handlers that also plays frames (kind 12), as the levers are.
fn lever_control(handlers: [u16; 3]) -> Vec<u16> {
    let mut words = control(handlers);
    words.extend([0; 6]);
    words
}

/// An image switch on `variable` with one image per value from `first`.
fn image_switch(variable: u16, first: u16, values: u16) -> Vec<u16> {
    (first..first + values)
        .fold(SwitchPayload::new(0xFFFF).images(variable), |p, id| {
            p.image(id, Some(PART))
        })
        .words()
}

/// A switch on `variable` that goes to `to` when it is 1.
fn way_when(variable: u16, to: u16) -> Vec<u16> {
    SwitchPayload::new(variable)
        .sub(5, &[0])
        .sub(5, &script(&[(CHANGE_CARD, 0, &[to, 0])]))
        .words()
}

/// The stack, read as Myst Island:
///
/// - 4003, the shore: the clock's face (var 43); the bridge while it is raised
///   (var 12); the wheels; the door to the stairs.
/// - 4006, the wheels: the button (handler 116), the minute and hour wheels, controls
///   whose handlers are the wheels'; the wheels' picture (var 37); back to the shore.
/// - 4009, the bridge: to the gears and back to the shore.
/// - 4113, the gears: back to the bridge; the reset lever and the two gear levers;
///   the gears' picture (var 40); its `INIT` and `EXIT` handlers.
/// - 4292, the door: to the stairs while the gears are open (var 40); to the shore.
/// - 4286, the stairs: back to the door.
fn archive() -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(544, 333, &[7; 3 * 544 * 333]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    let ids = (FACE_IMAGES..FACE_IMAGES + 144)
        .chain(WHEEL_IMAGES..WHEEL_IMAGES + 9)
        .chain(GEARS_IMAGES..GEARS_IMAGES + 2);
    for id in ids {
        let shade = u8::try_from(id % 251).unwrap();
        let part = direct_pict(20, 20, &[shade; 3 * 20 * 20]);
        archive = archive.resource(*b"PICT", id, None, &part);
    }
    let mut card = |id: u16, hotspots: HotspotListBuilder, scripts: Option<(Vec<u8>, Vec<u8>)>| {
        let view = CardBuilder::new()
            .image(101)
            .references(
                id,
                0,
                if scripts.is_some() { id } else { 0 },
                if scripts.is_some() { id } else { 0 },
            )
            .build();
        archive = std::mem::take(&mut archive)
            .resource(*b"VIEW", id, None, &view)
            .resource(*b"RLST", id, None, &hotspots.build());
        if let Some((init, exit)) = scripts {
            archive = std::mem::take(&mut archive)
                .resource(*b"INIT", id, None, &init)
                .resource(*b"EXIT", id, None, &exit);
        }
    };
    card(
        SHORE,
        HotspotListBuilder::new()
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(0),
                0,
                &image_switch(TIME, FACE_IMAGES, 144),
            )
            .hotspot(7, ENABLED, rect(1), 0, &way_when(12, BRIDGE_CARD))
            .go_to(0, rect(2), WHEELS)
            .go_to(0, rect(3), DOOR),
        None,
    );
    card(
        WHEELS,
        HotspotListBuilder::new()
            .hotspot(
                5,
                ENABLED,
                rect(0),
                0,
                &script(&[(CLOCK_BUTTON, 0, &[6006])]),
            )
            .hotspot(11, ENABLED, rect(1), 0, &control(MINUTE_WHEEL))
            .hotspot(11, ENABLED, rect(2), 0, &control(HOUR_WHEEL))
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(3),
                0,
                &image_switch(WHEELS_PICTURE, WHEEL_IMAGES, 9),
            )
            .go_to(0, rect(4), SHORE),
        None,
    );
    card(
        BRIDGE_CARD,
        HotspotListBuilder::new()
            .go_to(0, rect(0), GEARS)
            .go_to(0, rect(1), SHORE),
        None,
    );
    let init = CardScriptBuilder::new()
        .entry(0, GEARS_INIT, 0, &[], Some(1))
        .build();
    let exit = CardScriptBuilder::new()
        .entry(0, GEARS_EXIT, 0, &[], Some(0))
        .build();
    card(
        GEARS,
        HotspotListBuilder::new()
            .go_to(0, rect(0), BRIDGE_CARD)
            .hotspot(12, ENABLED, rect(1), 0, &lever_control(RESET_LEVER))
            .hotspot(12, ENABLED, rect(2), 0, &lever_control(RIGHT_LEVER))
            .hotspot(12, ENABLED, rect(3), 0, &lever_control(LEFT_LEVER))
            .hotspot(
                8,
                DRAWS_IMAGES,
                rect(4),
                0,
                &image_switch(40, GEARS_IMAGES, 2),
            ),
        Some((init, exit)),
    );
    card(
        DOOR,
        HotspotListBuilder::new()
            .hotspot(7, ENABLED, rect(0), 0, &way_when(40, STAIRS))
            .go_to(0, rect(1), SHORE),
        None,
    );
    card(
        STAIRS,
        HotspotListBuilder::new().go_to(0, rect(0), DOOR),
        None,
    );
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// The stack lowered with state, compiled and started, with how each still is made.
fn player() -> (Player, BTreeMap<ContentHash, Still>) {
    let mut archive = archive();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, SHORE).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    (Player::new(lowering.disc, &Limits::NATIVE), lowering.stills)
}

fn scene(card: u16) -> SceneId {
    SceneId(card.into())
}

/// How a gear lever is used: pulled and let go, or pulled and held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pull {
    Pull,
    Hold,
}

/// The lever a button of the gears' card is, and how it is used: its hotspot, and the
/// half of the lever it takes.
fn lever(button: &Button) -> Option<(u32, Pull)> {
    let hotspot = button.id.0 % BUTTON_ID_STEP;
    if ![LEFT_HOTSPOT, RIGHT_HOTSPOT].contains(&hotspot) {
        return None;
    }
    let [_, top, ..] = rect(i16::try_from(hotspot).unwrap());
    let pull = if button.rect.top == i32::from(top) {
        Pull::Pull
    } else {
        Pull::Hold
    };
    Some((hotspot, pull))
}

/// The gears, top to bottom, after a lever is used from `gears`, as the game turns
/// them: the lever's own gear one step, the middle gear one step, and one more if the
/// lever is held.
fn turned(gears: [u16; 3], (hotspot, pull): (u32, Pull)) -> [u16; 3] {
    let own = if hotspot == LEFT_HOTSPOT { 0 } else { 2 };
    let middle = match pull {
        Pull::Pull => 1,
        Pull::Hold => 2,
    };
    let mut next = gears;
    next[own] = (next[own] + 1) % 3;
    next[1] = (next[1] + middle) % 3;
    next
}

impl Player {
    fn time(&self) -> (u16, u16) {
        (self.value(HOUR), self.value(MINUTE))
    }

    fn gears_in(&self, state: &State) -> [u16; 3] {
        [TOP_GEAR, MIDDLE_GEAR, BOTTOM_GEAR].map(|n| self.value_in(state, n))
    }

    fn gears(&self) -> ([u16; 3], u16) {
        (self.gears_in(&self.state), self.value(WEIGHT))
    }

    /// Steps the hand of the wheel `hotspot` once: on its close-up by the button over
    /// the face, else by the wheel, which shows the close-up.
    fn press_wheel(&mut self, hotspot: u32) {
        let close_up = scene(if hotspot == HOUR_HOTSPOT {
            HOUR_CLOSE_UP
        } else {
            MINUTE_CLOSE_UP
        });
        if self.scene() == close_up {
            self.use_hotspot(FACE_BUTTON);
        } else {
            self.walk_to(scene(WHEELS));
            self.use_hotspot(hotspot);
        }
        assert_eq!(self.scene(), close_up);
    }

    /// Steps the wheel of `hotspot` until the clock shows `value` on it.
    fn set_wheel(&mut self, hotspot: u32, value: u16) {
        let number = if hotspot == HOUR_HOTSPOT {
            HOUR
        } else {
            MINUTE
        };
        for _ in 0..12 {
            if self.value(number) == value {
                return;
            }
            self.press_wheel(hotspot);
        }
        panic!("the wheel never shows {value}");
    }

    /// Uses a gear lever, if the card shows it.
    fn try_pull(&mut self, hotspot: u32, pull: Pull) -> bool {
        assert_eq!(self.scene(), scene(GEARS));
        self.try_use_where(|b| lever(b) == Some((hotspot, pull)))
    }

    fn pull(&mut self, hotspot: u32, pull: Pull) {
        assert!(self.try_pull(hotspot, pull), "no {pull:?} of {hotspot}");
    }

    /// The image of the clock's face drawn on the still shown, if any.
    fn face(&self, stills: &BTreeMap<ContentHash, Still>) -> Option<u16> {
        let menu = self.program.menu(self.state.menu).unwrap();
        let still = &stills[&menu.still.unwrap().hash];
        match still.layers.as_slice() {
            [] => None,
            [layer] => Some(layer.image.id - FACE_IMAGES),
            _ => panic!("{still:?}"),
        }
    }

    /// Raises the bridge from the wheels: sets the clock to the engine's time and
    /// presses the button.
    fn raise_bridge(&mut self) {
        self.set_wheel(HOUR_HOTSPOT, ANSWER_TIME.0);
        self.set_wheel(MINUTE_HOTSPOT, ANSWER_TIME.1);
        self.walk_to(scene(WHEELS));
        self.use_hotspot(BUTTON_HOTSPOT);
        assert_eq!(self.value(BRIDGE), 1);
    }
}

#[test]
fn the_wheels_step_the_clock_and_the_button_raises_the_bridge_at_the_engine_s_time() {
    let (mut p, stills) = player();
    assert_eq!(p.time(), (0, 0));
    // The shore shows the face at twelve, whatever the time.
    assert_eq!(p.face(&stills), Some(0));
    p.walk_to(scene(WHEELS));
    // At any other time, with the bridge down, the button does nothing.
    assert!(!p.try_use(BUTTON_HOTSPOT));
    // A wheel steps its hand and shows the hand's close-up, where the face shows the
    // hour on the hour, and the button over the face steps it again.
    p.use_hotspot(HOUR_HOTSPOT);
    assert_eq!((p.scene(), p.time()), (scene(HOUR_CLOSE_UP), (1, 0)));
    assert_eq!(p.face(&stills), Some(12));
    p.use_hotspot(FACE_BUTTON);
    assert_eq!((p.time(), p.face(&stills)), ((2, 0), Some(24)));
    // No way onto the bridge from a close-up; every way out leads to the wheels.
    assert!(!p.try_use(1));
    p.use_hotspot(OUT);
    assert_eq!(p.scene(), scene(WHEELS));
    // The minute's close-up shows twelve o'clock and the minute.
    p.use_hotspot(MINUTE_HOTSPOT);
    assert_eq!((p.scene(), p.time()), (scene(MINUTE_CLOSE_UP), (2, 1)));
    assert_eq!(p.face(&stills), Some(1));
    p.use_hotspot(TO_WHEELS);
    assert_eq!(p.scene(), scene(WHEELS));
    assert!(!p.try_use(BUTTON_HOTSPOT));
    // Each wheel goes round.
    p.set_wheel(HOUR_HOTSPOT, 11);
    p.press_wheel(HOUR_HOTSPOT);
    assert_eq!(p.time(), (0, 1));
    assert_eq!(p.face(&stills), Some(0));
    p.set_wheel(HOUR_HOTSPOT, ANSWER_TIME.0);
    p.set_wheel(MINUTE_HOTSPOT, ANSWER_TIME.1);
    assert_eq!(p.face(&stills), Some(ANSWER_TIME.1));
    p.walk_to(scene(SHORE));
    assert_eq!(p.face(&stills), Some(0));
    assert!(!p.try_use(1), "no way onto the bridge yet");
    p.walk_to(scene(WHEELS));
    p.use_hotspot(BUTTON_HOTSPOT);
    assert_eq!(p.value(BRIDGE), 1);
    // Raised, the button does nothing at the engine's time, and lowers the bridge at
    // any other.
    assert!(!p.try_use(BUTTON_HOTSPOT));
    p.use_hotspot(MINUTE_HOTSPOT);
    p.use_hotspot(OUT);
    p.use_hotspot(BUTTON_HOTSPOT);
    assert_eq!(p.value(BRIDGE), 0);
    p.raise_bridge();
    // The shore draws one look for the face; each close-up one for each of its hand's
    // twelve places.
    let looks = |id: u16| p.disc.scene(scene(id)).unwrap().variants.len() + 1;
    assert_eq!(looks(SHORE), 1);
    assert_eq!((looks(HOUR_CLOSE_UP), looks(MINUTE_CLOSE_UP)), (12, 12));
    p.walk_to(scene(BRIDGE_CARD));
    p.replays();
}

#[test]
fn the_bridge_rises_only_at_the_engine_s_time_and_the_gears_open_only_at_theirs() {
    let (p, _) = player();
    let vm = p.vm();
    let (mut raised, mut opened, mut stairs) = (0, 0, 0);
    let mut times = BTreeSet::new();
    for state in p.every_state() {
        let here = p.scene_in(&state);
        times.insert((p.value_in(&state, HOUR), p.value_in(&state, MINUTE)));
        if here == scene(STAIRS) {
            assert_eq!(p.value_in(&state, GEARS_OPEN), 1);
            stairs += 1;
        }
        if here == scene(BRIDGE_CARD) || here == scene(GEARS) {
            assert_eq!(p.value_in(&state, BRIDGE), 1);
        }
        let open = p.value_in(&state, GEARS_OPEN);
        let gears = p.gears_in(&state);
        let weight = p.value_in(&state, WEIGHT);
        if here == scene(GEARS) && open == 1 {
            assert_eq!((gears, weight), ([0; 3], 0), "kept at 0 while open");
        }
        for key in Key::ALL {
            let next = vm.press(state, key).unwrap();
            let time = (p.value_in(&state, HOUR), p.value_in(&state, MINUTE));
            if p.value_in(&state, BRIDGE) == 0 && p.value_in(&next, BRIDGE) == 1 {
                assert_eq!(time, ANSWER_TIME);
                raised += 1;
            }
            if open == 0 && p.value_in(&next, GEARS_OPEN) == 1 {
                opened += 1;
            }
            if key != Key::Enter || here != scene(GEARS) || open == 1 {
                continue;
            }
            // A lever opens the gears exactly when it turns them to the engine's
            // positions, the weight having somewhere to go.
            let menu = p.program.menu(state.menu).unwrap();
            let source = menu.button(state.button).unwrap().source;
            let buttons = &p.disc.scene(scene(GEARS)).unwrap().buttons;
            let Some(used) = buttons.iter().find(|b| b.id == source).and_then(lever) else {
                continue;
            };
            let steps = if used.1 == Pull::Hold { 2 } else { 1 };
            assert!(weight + steps <= WEIGHT_BOTTOM);
            let to = turned(gears, used);
            let opens = to == ANSWER_GEARS;
            assert_eq!(
                p.value_in(&next, GEARS_OPEN),
                u16::from(opens),
                "{gears:?} {used:?}"
            );
            if !opens {
                assert_eq!(
                    (p.gears_in(&next), p.value_in(&next, WEIGHT)),
                    (to, weight + steps)
                );
            }
        }
    }
    assert_eq!(times.len(), 144);
    assert!(raised > 0 && opened > 0 && stairs > 0);
}

#[test]
fn the_levers_open_the_gears_and_the_reset_lever_puts_them_back() {
    let (mut p, _) = player();
    p.raise_bridge();
    p.walk_to(scene(GEARS));
    assert_eq!(p.gears(), ([0; 3], 0));
    // Through the engine's positions while held, which is not enough.
    p.pull(LEFT_HOTSPOT, Pull::Hold);
    p.pull(LEFT_HOTSPOT, Pull::Hold);
    p.pull(RIGHT_HOTSPOT, Pull::Hold);
    assert_eq!(p.gears(), ([2, 0, 1], 6));
    assert_eq!(p.value(GEARS_OPEN), 0);
    // The reset lever winds the weight up and turns the gears back.
    p.use_hotspot(RESET_HOTSPOT);
    assert_eq!(p.gears(), ([0; 3], 0));
    assert!(!p.try_use(RESET_HOTSPOT), "already wound up");
    // Held twice and pulled once: the gears open.
    p.pull(LEFT_HOTSPOT, Pull::Hold);
    p.pull(LEFT_HOTSPOT, Pull::Hold);
    assert_eq!(p.gears(), ([2, 1, 0], 4));
    p.pull(RIGHT_HOTSPOT, Pull::Pull);
    assert_eq!(p.value(GEARS_OPEN), 1);
    assert!(!p.try_pull(LEFT_HOTSPOT, Pull::Pull), "the weight is down");
    p.walk_to(scene(STAIRS));
    // Coming back, they are still open; the reset lever shuts them.
    p.walk_to(scene(GEARS));
    assert_eq!(p.value(GEARS_OPEN), 1);
    p.use_hotspot(RESET_HOTSPOT);
    assert_eq!((p.value(GEARS_OPEN), p.gears()), (0, ([0; 3], 0)));
    p.replays();
}

#[test]
fn the_weight_stops_the_levers_once_down() {
    let (mut p, _) = player();
    p.raise_bridge();
    p.walk_to(scene(GEARS));
    for _ in 0..4 {
        p.pull(LEFT_HOTSPOT, Pull::Hold);
    }
    assert_eq!(p.gears().1, 8);
    assert!(!p.try_pull(LEFT_HOTSPOT, Pull::Hold));
    p.pull(LEFT_HOTSPOT, Pull::Pull);
    assert_eq!(p.gears(), ([2, 0, 0], WEIGHT_BOTTOM));
    for hotspot in [LEFT_HOTSPOT, RIGHT_HOTSPOT] {
        for pull in [Pull::Pull, Pull::Hold] {
            assert!(!p.try_pull(hotspot, pull));
        }
    }
    // Leaving the card and coming back starts it again, as the gears' `INIT` does.
    p.walk_to(scene(BRIDGE_CARD));
    p.walk_to(scene(GEARS));
    assert_eq!(p.gears(), ([0; 3], 0));
    p.replays();
}
