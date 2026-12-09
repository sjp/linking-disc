//! Lowering two synthetic ages into one disc: links between them become buttons to the
//! scene each arrives in, the ages' own variables stay apart, and each age's arrival
//! is a checkpoint whose region is the age's scenes.

use std::io::Cursor as Bytes;

use ld_ir::{Effect, Life, SceneId, VariableId};
use ld_mohawk::Archive;
use ld_myst::{Age, NavGraph, Stack, lower_game, lower_stack_with_state};
use ld_testkit::hotspot::{SwitchPayload, script};
use ld_testkit::picture::direct_pict;
use ld_testkit::{CardBuilder, HotspotListBuilder, MohawkBuilder};

const TOGGLE_VARIABLE: u16 = 0;
const CHANGE_CARD: u16 = 34;
const CHANGE_STACK: u16 = 40;
const ENABLED: u16 = 2;

/// Stoneship's chest valve, stored, 2 values, kept for the age.
const CHEST_VALVE: u16 = 6;
/// The age a link's first argument names: Selenitic, Stoneship and Myst Island's dock.
const TO_SELENITIC: u16 = 0;
const TO_STONESHIP: u16 = 1;
const TO_MYST_DOCK: u16 = 7;

fn rect(i: i16) -> [i16; 4] {
    [i, 0, i + 1, 1]
}

fn link(age: u16) -> Vec<u16> {
    script(&[(CHANGE_STACK, 0, &[age, 0, 0])])
}

/// An archive of cards, each a list of hotspots.
fn archive(cards: &[(u16, HotspotListBuilder)]) -> Archive<Bytes<Vec<u8>>> {
    let pict = direct_pict(8, 6, &[7; 3 * 8 * 6]);
    let mut archive = MohawkBuilder::new().resource(*b"PICT", 101, None, &pict);
    for (id, hotspots) in cards {
        let view = CardBuilder::new()
            .image(101)
            .references(*id, 0, 0, 0)
            .build();
        archive = archive.resource(*b"VIEW", *id, None, &view).resource(
            *b"RLST",
            *id,
            None,
            &hotspots.build(),
        );
    }
    Archive::open(Bytes::new(archive.build())).unwrap()
}

/// Myst Island: the dock 4134 and 4135, which links to Stoneship and to Selenitic.
fn myst() -> Archive<Bytes<Vec<u8>>> {
    archive(&[
        (4134, HotspotListBuilder::new().go_to(0, rect(0), 4135)),
        (
            4135,
            HotspotListBuilder::new()
                .go_to(0, rect(0), 4134)
                .hotspot(5, ENABLED, rect(1), 0, &link(TO_STONESHIP))
                .hotspot(5, ENABLED, rect(2), 0, &link(TO_SELENITIC)),
        ),
    ])
}

/// Stoneship: the arrival 2029, whose chest valve a button turns, and 2030, which
/// the valve opens the way to and which links back to Myst Island's dock.
fn stoneship() -> Archive<Bytes<Vec<u8>>> {
    let to_2030 = SwitchPayload::new(CHEST_VALVE)
        .sub(5, &[0])
        .sub(5, &script(&[(CHANGE_CARD, 0, &[2030, 0])]))
        .words();
    archive(&[
        (
            2029,
            HotspotListBuilder::new()
                .hotspot(7, ENABLED, rect(0), 0, &to_2030)
                .hotspot(
                    5,
                    ENABLED,
                    rect(1),
                    0,
                    &script(&[(TOGGLE_VARIABLE, CHEST_VALVE, &[])]),
                ),
        ),
        (
            2030,
            HotspotListBuilder::new().go_to(0, rect(0), 2029).hotspot(
                5,
                ENABLED,
                rect(1),
                0,
                &link(TO_MYST_DOCK),
            ),
        ),
    ])
}

#[test]
fn links_between_ages_on_the_disc_become_buttons() {
    let (mut a, mut b) = (myst(), stoneship());
    let myst = Stack::read("myst", &mut a).unwrap();
    let stone = Stack::read("stone", &mut b).unwrap();
    let (myst_graph, stone_graph) = (
        NavGraph::build(&myst, 4134).unwrap(),
        NavGraph::build(&stone, 2029).unwrap(),
    );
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
    let game = lower_game(&mut ages).unwrap();
    let disc = &game.disc;
    assert_eq!(disc.validate(), Ok(()));
    assert_eq!(disc.entry, SceneId(4134));
    let ids: Vec<u32> = disc.scenes.iter().map(|s| s.id.0).collect();
    assert_eq!(ids, [2029, 2030, 4134, 4135]);
    assert_eq!(game.ages.len(), 2);
    assert_eq!(game.ages[1].disc.scenes.len(), 2);

    // Myst Island links to Stoneship's arrival; the link to Selenitic, not on the
    // disc, is left.
    let goes = |scene: u32| -> Vec<Option<u32>> {
        let scene = disc.scene(SceneId(scene)).unwrap();
        scene
            .buttons
            .iter()
            .map(|b| b.action.go_to.map(|s| s.0))
            .collect()
    };
    assert_eq!(goes(4135), [Some(4134), Some(2029)]);
    assert_eq!(goes(2030), [Some(2029), Some(4134)]);

    // Stoneship's own variable has the age's part, and lives while play is there.
    let valve = VariableId(1 << 16 | u32::from(CHEST_VALVE));
    let toggle = &disc.scene(SceneId(2029)).unwrap().buttons[1];
    assert_eq!(toggle.action.effects, [Effect::Toggle { variable: valve }]);
    assert_eq!(
        disc.variable(valve).unwrap().life,
        Life::Local(vec![SceneId(2029), SceneId(2030)])
    );

    // Stoneship's arrival is the one checkpoint (the library is not on the disc), and
    // its region is the age's scenes.
    let checkpoints = disc.checkpoints.as_ref().unwrap();
    assert_eq!(checkpoints.scenes, [SceneId(2029)]);
    assert_eq!(checkpoints.named_in(SceneId(2030)), SceneId(2029));
}

#[test]
fn an_age_lowered_alone_leaves_its_links() {
    let mut a = myst();
    let stack = Stack::read("myst", &mut a).unwrap();
    let graph = NavGraph::build(&stack, 4134).unwrap();
    let lowering = lower_stack_with_state(&stack, &graph, &mut a).unwrap();
    let scene = lowering.disc.scene(SceneId(4135)).unwrap();
    assert_eq!(scene.buttons.len(), 1);
    let left = &lowering.report.state.as_ref().unwrap().actions_left;
    assert_eq!(left.get("links to other ages"), Some(&2));
}
