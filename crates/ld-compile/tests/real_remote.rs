//! Compiles Myst Island's lowering with state, from the archive extracted from the real
//! source disc, under both backends' limits, and prints what the remote's menus cost:
//! the scene dispatcher's program chains and commands in each titleset, against what
//! one central dispatcher would take, the commands that store the scene number, and the
//! menus that show the save code.
//! The archive is not in the repository, so the test is ignored by default; run it with
//! `cargo test -p ld-compile --test real_remote -- --ignored --nocapture`
//! after `linking-disc extract --source <image>` has filled `work/`.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

use ld_cache::fs::sorted_dir_entries;
use ld_compile::savecode::SaveCodes;
use ld_compile::{AdjacencyOverrides, Authoring, Command, Limits, compile};
use ld_ir::{SceneId, VideoStandard};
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

#[test]
#[ignore = "needs the archives extracted from the real source disc in work/"]
fn myst_island_dispatcher_command_counts() {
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

    // Four scenes have 309 menus each, more than a titleset holds under either
    // backend's limits until the menus no play reaches are pruned; the native writer
    // takes up to 32,767 program chains per domain, so the counts are for titlesets of
    // 512 menus and of 320, just above that.
    for menus_per_titleset in [512, 320] {
        let limits = Limits {
            menus_per_titleset,
            ..Limits::NATIVE
        };
        let name = format!("native, {menus_per_titleset} menus per titleset");
        let program = compile(
            &disc,
            &AdjacencyOverrides::default(),
            VideoStandard::Pal,
            &limits,
        )
        .unwrap_or_else(|e| panic!("{name}: {e}"));
        let counts: BTreeMap<_, _> = program.command_counts(limits.authoring).collect();
        let mut chains: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (at, menu) in program.menus() {
            if menu.scene == SceneId::DISPATCHER {
                chains.entry(at.titleset).or_default().push(counts[&at]);
            }
        }
        let home = program
            .menus()
            .find(|(_, m)| m.scene == SceneId::PAUSE_MENU)
            .map(|(at, _)| at.titleset)
            .unwrap();
        let total: usize = chains.values().flatten().sum();
        // One central dispatcher in the pause menu's titleset: one instruction per scene
        // there, and per scene elsewhere a jump to another titleset under a test.
        let across = match limits.authoring {
            Authoring::Native => 2,
            Authoring::Dvdauthor => 4,
        };
        let scenes_in = |t: u32| {
            program
                .menus()
                .filter(|(at, m)| at.titleset == t && !m.scene.is_screen())
                .map(|(_, m)| m.scene)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
        };
        let titlesets = u32::try_from(program.titlesets.len()).unwrap();
        let central_cases: usize = (1..=titlesets)
            .map(|t| scenes_in(t) * if t == home { 1 } else { across })
            .sum();
        let central = central_cases + central_cases.div_ceil(limits.commands_per_pgc - 1) - 1;
        let stores = program
            .menus()
            .filter(|(_, m)| m.still.is_some() && !m.scene.is_screen())
            .filter(|(_, m)| matches!(m.pre.first(), Some(Command::Set(s)) if s.gprm == 0))
            .count();
        let screens: Vec<String> = program
            .menus()
            .filter(|(_, m)| m.scene == SceneId::TITLE_MENU || m.scene == SceneId::PAUSE_MENU)
            .map(|(at, m)| format!("{} {}", m.scene, counts[&at]))
            .collect();
        println!(
            "{name}: {} scenes, {} menus in {} titlesets (pause menu in titleset {home}); \
             dispatcher chains by titleset {chains:?}: {total} commands in {} chains \
             (a central dispatcher would take about {central}); {stores} look menus store \
             the scene number; {}",
            disc.scenes.len(),
            program.menus().count(),
            titlesets,
            chains.values().map(Vec::len).sum::<usize>(),
            screens.join(", ")
        );
        // The save code's scenes: each symbol's screens and chains.
        let codes = SaveCodes::new(&disc)
            .unwrap()
            .expect("Myst Island has save codes");
        let symbol =
            |m: &ld_compile::Menu| (0..codes.len()).any(|p| m.scene == SceneId::save_code(p));
        let screens = program
            .menus()
            .filter(|(_, m)| symbol(m) && m.still.is_some())
            .count();
        let code_chains: Vec<usize> = program
            .menus()
            .filter(|(_, m)| symbol(m) && m.still.is_none())
            .map(|(at, _)| counts[&at])
            .collect();
        println!(
            "{name}: save code of {} symbols: {screens} screens and {} chains of {:?} \
             commands, {} menus in all",
            codes.len(),
            code_chains.len(),
            code_chains,
            screens + code_chains.len()
        );
        assert_eq!(program.screens.len(), 2 + screens);
        assert_eq!(chains.len(), program.titlesets.len());
        assert!(counts.values().all(|&n| n <= limits.commands_per_pgc));
    }
}
