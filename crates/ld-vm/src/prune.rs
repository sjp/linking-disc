//! Compiling a disc with only the menus play reaches: the program is compiled, checked,
//! and compiled again without the looks and scenes the exploration never showed, until
//! it shows them all.

use std::collections::{BTreeMap, BTreeSet};

use ld_compile::savecode::SaveCodes;
use ld_compile::{
    AdjacencyOverrides, CompileError, CompiledDisc, KeptLooks, Limits, ShownLook, compile_keeping,
};
use ld_ir::{Disc, Life, SceneId, VariableId, VideoStandard};

use crate::check::{Finding, FindingKind, Options, Report, check};

/// The most times a disc is compiled again without what the last check did not reach.
const MAX_ROUNDS: usize = 4;

/// A disc compiled without the menus no play reaches.
#[derive(Debug)]
pub struct Pruned {
    /// The disc compiled, without the scenes play never reaches.
    pub disc: Disc,
    /// The program.
    pub program: CompiledDisc,
    /// The check of the program.
    pub report: Report,
    /// The menus left out, over every round: those of looks no play shows, and those
    /// of scenes no play reaches.
    pub menus_pruned: usize,
    /// The scenes no play reaches, left out of the disc, in ID order.
    pub scenes_pruned: Vec<SceneId>,
    /// The number of times the disc was compiled.
    pub rounds: usize,
}

/// The code of each checkpoint of `disc` with every progress variable at its initial
/// value, for the exploration to type ([`Options::codes`]); none for a disc without
/// save codes.
pub fn checkpoint_codes(disc: &Disc) -> Vec<Vec<u8>> {
    let Ok(Some(codes)) = SaveCodes::new(disc) else {
        return Vec::new();
    };
    let values: BTreeMap<VariableId, u16> =
        disc.variables.iter().map(|v| (v.id, v.initial)).collect();
    codes
        .scenes()
        .iter()
        .filter_map(|&scene| codes.spell(scene, &values).ok())
        .map(|code| code.0)
        .collect()
}

/// Compiles `disc` as [`ld_compile::compile`] does and checks the program with
/// `options`, the codes of [`checkpoint_codes`] added to those it types, then compiles
/// it again without what the check found no play reaches, until nothing is left out:
///
/// - the looks of a scene that no play shows, while other looks of it are shown
///   (`unused_menu`);
/// - the scenes of the disc that no play reaches at all (`unreachable_menu`), with the
///   buttons that lead to them, other than the entry and the checkpoints.
///
/// The disc's own screens (the code and pages screens, the keypads and the loader)
/// are kept whole, as their menus follow from codes and pages the exploration samples:
/// their unused menus are reported as allowed. So are a scene's chains of commands
/// that no play enters, the far ends of tests that never pass, which go only with the
/// looks. If the exploration stops at its bound,
/// nothing is pruned and the unreached menus are reported as allowed too: states may
/// be missing.
pub fn compile_pruned(
    disc: &Disc,
    overrides: &AdjacencyOverrides,
    standard: VideoStandard,
    limits: &Limits,
    options: &Options,
) -> Result<Pruned, CompileError> {
    let mut options = options.clone();
    options.codes.extend(checkpoint_codes(disc));
    let mut disc = disc.clone();
    let mut keep = KeptLooks::default();
    let mut scenes_pruned = BTreeSet::new();
    let mut first_menus = None;
    let mut rounds = 0;
    loop {
        rounds += 1;
        let program = compile_keeping(&disc, overrides, standard, limits, &keep)?;
        let mut report = check(&program, &options);
        // The bound counts whether or not `options` allows stopping at it.
        let bounded = report
            .findings
            .iter()
            .chain(&report.allowed)
            .any(|f| f.kind() == FindingKind::StateBound);
        let ours: BTreeSet<SceneId> = disc.scenes.iter().map(|s| s.id).collect();
        // Findings left as allowed: the screens' unused menus, and with a bound, every
        // menu not reached.
        let (allowed, findings): (Vec<Finding>, Vec<Finding>) =
            std::mem::take(&mut report.findings)
                .into_iter()
                .partition(|f| match *f {
                    Finding::UnusedMenu { menu, scene } => {
                        bounded
                            || !ours.contains(&scene)
                            || program.menu(menu).is_some_and(|m| m.still.is_none())
                    }
                    Finding::UnreachableMenu { .. } => bounded,
                    _ => false,
                });
        report.findings = findings;
        report.allowed.extend(allowed);
        report.allowed.sort();
        let menus = program.menus().count();
        let first = *first_menus.get_or_insert(menus);

        let unused: BTreeSet<SceneId> = report
            .findings
            .iter()
            .filter_map(|f| match *f {
                Finding::UnusedMenu { scene, .. } => Some(scene),
                _ => None,
            })
            .collect();
        let checkpoints: BTreeSet<SceneId> = disc
            .checkpoints
            .iter()
            .flat_map(|c| c.scenes.iter().copied())
            .collect();
        let unreachable: BTreeSet<SceneId> = report
            .findings
            .iter()
            .filter_map(|f| match *f {
                Finding::UnreachableMenu { scene, .. }
                    if ours.contains(&scene)
                        && scene != disc.entry
                        && !checkpoints.contains(&scene) =>
                {
                    Some(scene)
                }
                _ => None,
            })
            .collect();
        // The looks each scene with unused menus shows.
        let mut kept = keep.clone();
        for scene in &unused {
            kept.0.insert(*scene, BTreeSet::new());
        }
        for path in &report.paths {
            if unused.contains(&path.scene)
                && let Some(look) = program.menu(path.menu).and_then(ShownLook::of)
            {
                kept.0.entry(path.scene).or_default().insert(look);
            }
        }
        if bounded || rounds == MAX_ROUNDS || (kept == keep && unreachable.is_empty()) {
            return Ok(Pruned {
                disc,
                program,
                report,
                menus_pruned: first - menus,
                scenes_pruned: scenes_pruned.into_iter().collect(),
                rounds,
            });
        }
        keep = kept;
        drop_scenes(&mut disc, &unreachable);
        for scene in &unreachable {
            keep.0.remove(scene);
        }
        scenes_pruned.extend(unreachable);
    }
}

/// Takes `gone` out of `disc`, with the buttons that lead there.
fn drop_scenes(disc: &mut Disc, gone: &BTreeSet<SceneId>) {
    disc.scenes.retain(|s| !gone.contains(&s.id));
    for scene in &mut disc.scenes {
        scene
            .buttons
            .retain(|b| b.action.go_to.is_none_or(|to| !gone.contains(&to)));
    }
    for v in &mut disc.variables {
        if let Life::Local(list) = &mut v.life {
            list.retain(|s| !gone.contains(s));
        }
    }
    // A variable local only to scenes taken out, which nothing left reads or writes.
    let mut used = BTreeSet::new();
    for scene in &disc.scenes {
        for v in &scene.variants {
            v.when.variables(&mut used);
        }
        used.extend(scene.on_enter.iter().map(|e| e.variable()));
        for b in &scene.buttons {
            if let Some(c) = &b.when {
                c.variables(&mut used);
            }
            used.extend(b.action.effects.iter().map(|e| e.variable()));
        }
    }
    disc.variables.retain(|v| {
        used.contains(&v.id) || !matches!(&v.life, Life::Local(list) if list.is_empty())
    });
    if let Some(checkpoints) = &mut disc.checkpoints {
        for region in &mut checkpoints.regions {
            region.scenes.retain(|s| !gone.contains(s));
        }
    }
}
