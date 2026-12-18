//! The courtyard boxes and the sunken ship of Myst Island, from the archive extracted
//! from the real source disc, lowered with state, compiled and played by `ld-vm`: each
//! box opens and shuts on its card, the ship stays sunk until the boxes open are the
//! engine's answer, rises then, and sinks again as soon as they are not; afloat, the
//! dock leads onto it and on to the Stoneship book in its cabin. The keys are found by
//! walking and by the buttons' hotspots, not written down. The archive is not in the
//! repository, so the test is ignored by default; run it with
//! `cargo test -p ld-vm --test real_courtyard -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

mod common;

use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use common::Player;
use ld_cache::fs::sorted_dir_entries;
use ld_compile::Limits;
use ld_ir::SceneId;
use ld_mohawk::Archive;
use ld_myst::{NavGraph, Stack, lower_stack_with_state, start_card};

/// `myst.dat` from the first extract stage output under `work/` that has one.
fn myst_archive() -> Option<PathBuf> {
    let extract = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../work/extract");
    sorted_dir_entries(&extract)
        .ok()?
        .iter()
        .map(|k| k.path().join("files/myst.dat"))
        .find(|p| p.is_file())
}

/// The ship afloat, and the boxes open, a bit each of the boxes 26 to 33.
const SHIP_AFLOAT: u32 = 10;
const BOXES_OPEN: u32 = 1107;

/// The boxes open that raise the ship: the leaf (27), the snake (30) and the beetle (31).
const ANSWER: u16 = 1 << 1 | 1 << 4 | 1 << 5;

/// The box cards, by the box's catalogue number from 26, and the box's hotspot on each.
const BOX_CARDS: [u16; 8] = [4275, 4272, 4269, 4266, 4263, 4260, 4257, 4278];
const BOX_HOTSPOTS: [u32; 8] = [1, 1, 1, 3, 1, 1, 1, 3];

/// The dock and its way onto the ship; the ship's cards, the last its cabin with the
/// Stoneship book.
const DOCK: SceneId = SceneId(4149);
const ONTO_SHIP: u32 = 2;
const SHIP: [u16; 10] = [4022, 4024, 4025, 4027, 4028, 4030, 4031, 4032, 4033, 4034];
const CABIN: SceneId = SceneId(4034);

/// Myst Island lowered with state, compiled and started, or `None` without the archive.
fn player() -> Option<Player> {
    let Some(path) = myst_archive() else {
        eprintln!("skipped: no extracted myst.dat under work/extract");
        return None;
    };
    let mut archive = Archive::open(BufReader::new(File::open(&path).unwrap())).unwrap();
    let stack = Stack::read("myst", &mut archive).unwrap();
    let graph = NavGraph::build(&stack, start_card("myst").unwrap()).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut archive).unwrap();
    // Some scenes have more menus than a titleset holds, and the clock tower's gears
    // clips that could take more bytes than its menus hold, until the menus no play
    // reaches are pruned; the native writer takes up to 32,767 program chains in a
    // titleset's menu domain.
    let limits = Limits {
        menus_per_titleset: 4096,
        menu_vob_bytes: u64::MAX,
        ..Limits::NATIVE
    };
    Some(Player::new(lowering.disc, &limits))
}

fn box_card(number: u16) -> SceneId {
    SceneId(BOX_CARDS[usize::from(number - 26)].into())
}

impl Player {
    fn open(&self, number: u16) -> bool {
        self.value(BOXES_OPEN) & 1 << (number - 26) != 0
    }

    fn afloat(&self) -> bool {
        self.value(SHIP_AFLOAT) == 1
    }

    /// Opens or shuts the box of catalogue number `number` on its card.
    fn flip(&mut self, number: u16) {
        self.walk_to(box_card(number));
        let was = self.open(number);
        self.use_hotspot(BOX_HOTSPOTS[usize::from(number - 26)]);
        assert_eq!(self.scene(), box_card(number));
        assert_eq!(self.open(number), !was, "box {number}");
        assert_eq!(self.afloat(), self.value(BOXES_OPEN) == ANSWER);
    }

    /// Whether the dock leads onto the ship.
    fn boards(&mut self) -> bool {
        self.walk_to(DOCK);
        self.try_use(ONTO_SHIP)
    }
}

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn the_ship_rises_at_the_answer_and_leads_to_stoneship() {
    let Some(mut p) = player() else {
        return;
    };
    // Each box card shows its box, shut or open; the ship's cards are lowered.
    for card in BOX_CARDS {
        let scene = p.disc.scene(SceneId(card.into())).unwrap();
        assert_eq!(scene.variants.len() + 1, 2, "card {card}");
    }
    for card in SHIP {
        assert!(p.disc.scene(SceneId(card.into())).is_some(), "card {card}");
    }
    let menus = |p: &Player, cards: &[u16]| {
        p.program
            .menus()
            .filter(|(_, m)| cards.iter().any(|&c| m.scene == SceneId(c.into())))
            .count()
    };
    println!(
        "{} menus for the box cards, {} for the ship's",
        menus(&p, &BOX_CARDS),
        menus(&p, &SHIP)
    );
    assert!(!p.boards(), "the ship is sunk at the start");
    // Each box opens and shuts, and alone raises nothing.
    for number in 26..=33 {
        p.flip(number);
        assert!(!p.afloat());
        p.flip(number);
    }
    assert_eq!(p.value(BOXES_OPEN), 0);
    // The answer's boxes: the ship rises with the third.
    p.flip(27);
    p.flip(30);
    assert!(!p.afloat());
    p.flip(31);
    assert!(p.afloat());
    // Another box open as well sinks it; shut again, it rises.
    p.flip(26);
    assert!(!p.afloat());
    assert!(!p.boards());
    p.flip(26);
    assert!(p.afloat());
    // Afloat, the dock leads onto the ship and on to its cabin.
    assert!(p.boards());
    assert_eq!(p.scene(), SceneId(4024));
    p.walk_to(CABIN);
    println!("to the ship's cabin: {} keys", p.keys.len());
    p.replays();
}
