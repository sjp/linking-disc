//! Compiling a disc with only the menus play reaches: the program is compiled, checked
//! by components, and compiled again without the looks and scenes the exploration never
//! showed, until it shows them all.

use std::collections::{BTreeMap, BTreeSet};

use ld_compile::savecode::SaveCodes;
use ld_compile::{
    AdjacencyOverrides, Allocation, CompileError, CompiledDisc, GPRMS, KeptLooks, Limits,
    ProgramRegister, ShownLook, allocate, compile_keeping,
};
use ld_ir::{Condition, Disc, Life, Scene, SceneId, VariableId, VideoStandard};

use crate::check::{
    Area, Component, Finding, FindingKind, Options, Region, Report, check_confirming,
};
use crate::machine::Bits;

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
    /// The number of menus of each scene the first time the disc was compiled, before
    /// any was left out.
    pub menus_before: BTreeMap<SceneId, usize>,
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

/// The variables a scene reads or changes.
fn used_in(scene: &Scene) -> BTreeSet<VariableId> {
    let mut used = BTreeSet::new();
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
    used
}

/// The variables a scene changes.
fn written_in(scene: &Scene) -> BTreeSet<VariableId> {
    let mut written: BTreeSet<VariableId> = scene.on_enter.iter().map(|e| e.variable()).collect();
    for b in &scene.buttons {
        written.extend(b.action.effects.iter().map(|e| e.variable()));
    }
    written
}

/// `options` with what lets the exploration of `disc`'s program, compiled under
/// `limits`, take its state apart, from where the disc keeps its variables:
///
/// - in each scene, the bits of the variables local to other scenes, which play
///   resets on entering them, and the scratch register are dead (bits no variable
///   has are not: they are always 0, and a comparison of a whole register reads them)
///   ([`Options::dead`]);
/// - each checkpoint region whose scenes use no game-long variable but those kept in
///   save codes (an age that resets its own state on entry, say) is a [`Region`] whose
///   frame is every other game-long variable;
/// - the disc's own screens read only the variables a save code keeps and the
///   pages': the rest is their frame ([`Options::screen_frame`]), within the regions
///   too;
/// - the variables kept in save codes or read by the pages screen are *shared*, and so
///   are the game-long variables a scene uses with one of them. The other game-long
///   variables used together, in one scene or through a chain of scenes that each use
///   some of them, are a group, and each group whose scenes lie outside those regions
///   is an [`Area`] of those scenes: a puzzle of Myst Island, say, whose state only its
///   own scenes read. A group that some scene uses with shared variables (a puzzle
///   that shows a switch read with the pages, say) is an area only if play can go
///   between its scenes without leaving them;
/// - the scenes outside those regions and areas that keep state of their own (a book
///   whose page only its scene keeps, say), each group of them sharing such
///   variables, are a [`Region`] whose frame is every game-long variable they do not
///   use;
/// - within each of those regions, the variables kept only in some scenes (so reset
///   on entering them) that only the region's scenes use, but not every scene they
///   are kept in, in groups as above, are each an [`Area`] of the scenes that use
///   them: a puzzle of an age, whose state the age's other scenes do not read, or the
///   controls of a panel, each shown and set on a close-up of its own. The region's
///   own variables the area's scenes write besides are its [`Area::keys`]: a flag
///   that a control is at the answer, which the panel's check reads. Where some of an
///   area's bits hold another variable, kept only in other scenes, they are that
///   variable's ([`Area::elsewhere`]);
/// - each area outside those regions is a [`Region`] too, of its scenes, whose frame
///   is every game-long variable they do not use and whose loose bits are the area's
///   ([`Region::loose`]): a puzzle of the island is explored once for each way into it
///   play cannot set to another, not once for every state of the rest of the island;
/// - the scenes of each checkpoint region left outside those regions that use no
///   variable at all (the island's walks between its puzzles and switches) are a
///   [`Region`] of walks ([`Region::walks`]), whose frame is the state kept over them;
/// - states are told apart by menu ([`Options::by_menu`]).
///
/// Each of these only lets the exploration visit fewer states for the same menus:
/// [`Region`] and [`Area`] say why a frame and an area are exact, and a dead bit read,
/// or an area entered with a value that leads elsewhere, is a finding.
pub fn exploration_options(
    disc: &Disc,
    limits: &Limits,
    options: &Options,
) -> Result<Options, CompileError> {
    let mut options = options.clone();
    options.by_menu = true;
    let allocation = allocate(disc, limits)?;
    let bits = |variables: &mut dyn Iterator<Item = VariableId>| {
        let mut bits: Bits = [0; GPRMS as usize];
        for v in variables {
            if let Some(f) = allocation.field(v) {
                bits[usize::from(f.gprm)] |= f.mask();
            }
        }
        bits
    };
    options.dead = dead_bits(disc, &allocation);
    let held = bits(&mut disc.variables.iter().map(|v| v.id));

    // Where the bits of `variables` (those of an area of `scenes`) hold another
    // variable, kept only in other scenes and sharing their place in the registers.
    let elsewhere = |variables: &BTreeSet<VariableId>, scenes: &BTreeSet<SceneId>| {
        let area = bits(&mut variables.iter().copied());
        let mut out: BTreeMap<SceneId, Bits> = BTreeMap::new();
        for v in disc.variables.iter().filter(|v| !variables.contains(&v.id)) {
            let own = bits(&mut std::iter::once(v.id));
            let shared: Bits = std::array::from_fn(|g| own[g] & area[g]);
            if shared == [0; GPRMS as usize] {
                continue;
            }
            let kept: Vec<SceneId> = match &v.life {
                Life::Local(list) => list.clone(),
                Life::Game | Life::Progress => disc.scenes.iter().map(|s| s.id).collect(),
            };
            for s in kept.into_iter().filter(|s| !scenes.contains(s)) {
                let held = out.entry(s).or_insert([0; GPRMS as usize]);
                for g in 0..GPRMS as usize {
                    held[g] |= shared[g];
                }
            }
        }
        out
    };

    let game_long: BTreeSet<VariableId> = disc
        .variables
        .iter()
        .filter(|v| v.life == Life::Game)
        .map(|v| v.id)
        .collect();
    let by_id: BTreeMap<SceneId, &Scene> = disc.scenes.iter().map(|s| (s.id, s)).collect();
    for region in disc.checkpoints.iter().flat_map(|c| &c.regions) {
        let used: BTreeSet<VariableId> = region
            .scenes
            .iter()
            .filter_map(|s| by_id.get(s))
            .flat_map(|s| used_in(s))
            .collect();
        if used.is_disjoint(&game_long) {
            options.regions.push(Region {
                scenes: region.scenes.iter().copied().collect(),
                frame: bits(&mut game_long.iter().copied()),
                loose: [0; GPRMS as usize],
                walks: false,
            });
        }
    }

    let mut read_by_screens: BTreeSet<VariableId> = disc
        .variables
        .iter()
        .filter(|v| v.life == Life::Progress)
        .map(|v| v.id)
        .collect();
    if let Some(pages) = &disc.pages {
        read_by_screens.insert(pages.carried);
        read_by_screens.extend(pages.books.iter().map(|b| b.variable));
    }
    let read = bits(&mut read_by_screens.iter().copied());
    let all = held;
    options.screen_frame = std::array::from_fn(|g| all[g] & !read[g]);

    let in_regions: BTreeSet<SceneId> = options
        .regions
        .iter()
        .flat_map(|r| r.scenes.iter().copied())
        .collect();
    // The variables a scene uses together with one the screens read are shared with
    // the rest of the game: they do not make an area, nor tie the others a scene uses
    // to them. But for one that only the scenes of one group change, such as the ship
    // afloat, which the courtyard's boxes set by the boxes open: that one may
    // summarise the group, as a key of its area.
    let mut writers: BTreeMap<VariableId, BTreeSet<SceneId>> = BTreeMap::new();
    for scene in &disc.scenes {
        for v in written_in(scene) {
            writers.entry(v).or_default().insert(scene.id);
        }
    }
    let written_only_in = |v: &VariableId, scenes: &BTreeSet<SceneId>| {
        writers.get(v).is_some_and(|w| w.is_subset(scenes))
    };
    let mut summaries: BTreeSet<VariableId> = read_by_screens
        .iter()
        .filter(|v| writers.contains_key(v))
        .copied()
        .collect();
    let (shared, groups) = loop {
        let mut shared = read_by_screens.clone();
        for scene in &disc.scenes {
            let used = used_in(scene);
            if used
                .iter()
                .any(|v| read_by_screens.contains(v) && !summaries.contains(v))
            {
                shared.extend(used.intersection(&game_long));
            }
        }
        let groups = groups(disc, &shared);
        let apart: Vec<VariableId> = summaries
            .iter()
            .filter(|v| !groups.iter().any(|(_, scenes)| written_only_in(v, scenes)))
            .copied()
            .collect();
        if apart.is_empty() {
            break (shared, groups);
        }
        for v in apart {
            summaries.remove(&v);
        }
    };
    // The scenes that keep state of their own over several scenes (a panel and its
    // close-ups), which are regions of their own rather than parts of an area; a
    // variable kept for a whole visit of an age (whose scenes hold the age's
    // checkpoint) keeps them in no group.
    let checkpoint_scenes: BTreeSet<SceneId> = disc
        .checkpoints
        .iter()
        .flat_map(|c| c.scenes.iter().copied())
        .collect();
    let keeping: BTreeSet<SceneId> = keeping_their_own(disc, &in_regions, &checkpoint_scenes)
        .into_iter()
        .filter(|scenes| scenes.len() > 1)
        .flatten()
        .collect();
    for (variables, scenes) in groups {
        let game_only = variables
            .iter()
            .all(|v| game_long.contains(v) && !read_by_screens.contains(v));
        // The shared variables the group's scenes change: its keys, if no other
        // scene changes them.
        let changed: BTreeSet<VariableId> = scenes
            .iter()
            .filter_map(|s| by_id.get(s))
            .flat_map(|s| written_in(s))
            .filter(|v| shared.contains(v))
            .collect();
        let summarised = changed.iter().all(|v| written_only_in(v, &scenes));
        // A group some scene uses with shared variables is taken apart from them only
        // if they change only with it (as its keys), or if play can go between its
        // scenes without leaving them.
        let with_shared = scenes
            .iter()
            .filter_map(|s| by_id.get(s))
            .any(|s| !used_in(s).is_disjoint(&shared));
        let keys = changed
            .iter()
            .filter(|v| written_only_in(v, &scenes))
            .copied()
            .collect::<Vec<_>>();
        let area = Area {
            bits: bits(&mut variables.iter().copied()),
            keys: bits(&mut keys.into_iter()),
            elsewhere: elsewhere(&variables, &scenes),
            scenes,
        };
        if game_only
            && area.scenes.is_disjoint(&in_regions)
            && area.scenes.is_disjoint(&keeping)
            && (!with_shared || summarised || connected(&by_id, &area.scenes))
        {
            options.areas.push(area);
        }
    }

    let in_areas: BTreeSet<SceneId> = options
        .areas
        .iter()
        .flat_map(|a| a.scenes.iter().copied())
        .collect();
    for scenes in keeping_their_own(disc, &in_regions, &in_areas) {
        if !scenes.is_disjoint(&in_areas) {
            continue;
        }
        let used: BTreeSet<VariableId> = scenes
            .iter()
            .filter_map(|s| by_id.get(s))
            .flat_map(|s| used_in(s))
            .collect();
        // The variables kept for the whole game (in save codes or not), and those
        // kept over all the scenes and more (the island's match, kept for a visit),
        // that the scenes do not use.
        let frame = bits(&mut around(disc, &scenes).filter(|v| !used.contains(v)));
        if frame != [0; GPRMS as usize] {
            options.regions.push(Region {
                scenes,
                frame,
                loose: [0; GPRMS as usize],
                walks: false,
            });
        }
    }

    // Within each region, the variables of its own that only some of the scenes they
    // are kept in use.
    let regions: Vec<BTreeSet<SceneId>> =
        options.regions.iter().map(|r| r.scenes.clone()).collect();
    let local: BTreeSet<VariableId> = disc
        .variables
        .iter()
        .filter(|v| matches!(v.life, Life::Local(_)))
        .map(|v| v.id)
        .collect();
    for region in &regions {
        for (variables, scenes) in own_groups(disc, region) {
            // What the area's scenes write of the region's own state but the area's
            // may summarise it: a panel's flag that a control is at the answer.
            let written: BTreeSet<VariableId> = scenes
                .iter()
                .filter_map(|s| by_id.get(s))
                .flat_map(|s| written_in(s))
                .filter(|v| local.contains(v) && !variables.contains(v))
                .collect();
            let area = Area {
                bits: bits(&mut variables.iter().copied()),
                elsewhere: elsewhere(&variables, &scenes),
                scenes,
                keys: bits(&mut written.into_iter()),
            };
            if area.scenes != *region {
                options.areas.push(area);
            }
        }
    }

    // Each area outside the regions is a region of its own too, with its bits loose: the
    // puzzle is explored once for each way into it that play cannot set to another,
    // rather than once for every state of the rest of the island.
    let island_areas: Vec<(BTreeSet<SceneId>, Bits)> = options
        .areas
        .iter()
        .filter(|a| regions.iter().all(|r| r.is_disjoint(&a.scenes)))
        .map(|a| (a.scenes.clone(), a.bits))
        .collect();
    for (scenes, loose) in island_areas {
        let used: BTreeSet<VariableId> = scenes
            .iter()
            .filter_map(|s| by_id.get(s))
            .flat_map(|s| used_in(s))
            .collect();
        let frame = bits(&mut around(disc, &scenes).filter(|v| !used.contains(v)));
        options.regions.push(Region {
            scenes,
            frame,
            loose,
            walks: false,
        });
    }

    // The scenes of each checkpoint region left outside every region that use no
    // variable at all (the island's walks between its puzzles, switches and books) are
    // a region of walks, whose frame is the state kept over them: they are explored
    // once, rather than once for every value of the island's shared state, and their
    // ways out replayed for each value met.
    let in_any: BTreeSet<SceneId> = options
        .regions
        .iter()
        .flat_map(|r| r.scenes.iter().copied())
        .collect();
    for region in disc.checkpoints.iter().flat_map(|c| &c.regions) {
        let walks: BTreeSet<SceneId> = region
            .scenes
            .iter()
            .filter(|s| !in_any.contains(s))
            .filter(|s| by_id.get(s).is_some_and(|scene| used_in(scene).is_empty()))
            .copied()
            .collect();
        if walks.is_empty() {
            continue;
        }
        let frame = bits(&mut around(disc, &walks));
        if frame != [0; GPRMS as usize] {
            options.regions.push(Region {
                scenes: walks,
                frame,
                loose: [0; GPRMS as usize],
                walks: true,
            });
        }
    }
    Ok(options)
}

/// The bits dead in each scene of `disc`, with its variables kept as `allocation`
/// says: those of the variables local to other scenes, which play resets on entering
/// them, the scratch register, and the save code's registers (bits no variable has
/// are not: they are always 0, and a comparison of a whole register reads them).
fn dead_bits(disc: &Disc, allocation: &Allocation) -> BTreeMap<SceneId, Bits> {
    let bits = |variables: &mut dyn Iterator<Item = VariableId>| {
        let mut bits: Bits = [0; GPRMS as usize];
        for v in variables {
            if let Some(f) = allocation.field(v) {
                bits[usize::from(f.gprm)] |= f.mask();
            }
        }
        bits
    };
    let scratch = usize::from(ProgramRegister::Scratch.gprm());
    let accumulators = (
        usize::from(ProgramRegister::SaveCode.gprm()),
        usize::from(ProgramRegister::SaveCodeRest.gprm()),
    );
    let held = bits(&mut disc.variables.iter().map(|v| v.id));
    disc.scenes
        .iter()
        .map(|scene| {
            let live = bits(&mut disc.variables.iter().filter_map(|v| match &v.life {
                Life::Local(scenes) if !scenes.contains(&scene.id) => None,
                _ => Some(v.id),
            }));
            let mut dead: Bits = [0; GPRMS as usize];
            for g in allocation.game.iter() {
                let g = usize::from(g);
                dead[g] = held[g] & !live[g];
            }
            for g in [scratch, accumulators.0, accumulators.1] {
                dead[g] = u16::MAX;
            }
            (scene.id, dead)
        })
        .collect()
}

/// `options` with what lets the exploration of `disc`'s program, compiled under
/// `limits`, take its state apart by [`Component`]s, from where the disc keeps its
/// variables:
///
/// - the dead bits of each scene, as [`exploration_options`] gives them;
/// - each variable is a component, kept in the scenes it is local to, or in every
///   scene; but variables of the same life that a button changes together, other
///   than each to a constant, are one component, while their values together are at
///   most [`MOST_JOINT_VALUES`]: play may tie their values to each other (a dial and
///   the flag that it is at its answer, say), and kept apart, every combination of
///   them would be explored. So are a variable a button steps (changes other than to
///   a constant) and the others kept in the same scenes that the button is shown for:
///   the tree rises only with the pilot lit and the valve past the balance, so play
///   never gives some of their values together;
/// - states are told apart by menu ([`Options::by_menu`]).
///
/// The exploration then stands for every state play reaches, and perhaps more
/// ([`Component`] says why).
pub fn component_options(
    disc: &Disc,
    limits: &Limits,
    options: &Options,
) -> Result<Options, CompileError> {
    let mut options = options.clone();
    options.by_menu = true;
    let allocation = allocate(disc, limits)?;
    options.dead = dead_bits(disc, &allocation);
    options.components = components(disc, &allocation);
    Ok(options)
}

/// The most values a component of several variables may take, all told: a press that
/// reads a component is made with each of its values.
pub const MOST_JOINT_VALUES: u64 = 4096;

/// The components of `disc`'s state, as [`component_options`] says.
///
/// A variable whose values are a power of two may hold fields side by side (a flag
/// for each of a panel's controls, a digit for each dial): its *pieces* are the bits
/// that the buttons' steps and flips change together. Pieces rather than whole
/// variables are merged, so that each control may be one component with its own
/// flag; merges are made from the fewest values together up, while the bound allows.
/// The pieces of a variable merged with no other variable are one component again.
fn components(disc: &Disc, allocation: &Allocation) -> Vec<Component> {
    let index: BTreeMap<VariableId, usize> = disc
        .variables
        .iter()
        .enumerate()
        .map(|(i, v)| (v.id, i))
        .collect();
    let effects = || {
        disc.scenes.iter().flat_map(|s| {
            s.buttons
                .iter()
                .flat_map(|b| &b.action.effects)
                .chain(&s.on_enter)
        })
    };
    // The bits each variable's flips flip, one at a time.
    let mut flipped: Vec<u16> = vec![0; disc.variables.len()];
    for e in effects() {
        if let ld_ir::Effect::FlipBits { variable, mask } = *e
            && let Some(&i) = index.get(&variable)
            && mask.is_power_of_two()
        {
            flipped[i] |= mask;
        }
    }
    // The bits of a variable's value that an effect may change: those of a flip, the
    // bit a step of a bit's value sets or clears where that bit is also flipped (a
    // flag known to be clear or set), else the bits from a step's lowest up (with the
    // carry), or every bit.
    let changes = |e: &ld_ir::Effect, i: usize| -> u16 {
        let values = disc.variables[i].values;
        let all = u16::MAX >> (values.max(2) - 1).leading_zeros();
        if !values.is_power_of_two() {
            return all;
        }
        match *e {
            ld_ir::Effect::FlipBits { mask, .. } => mask & all,
            ld_ir::Effect::Add { amount, .. } | ld_ir::Effect::Subtract { amount, .. }
                if amount.is_power_of_two() && flipped[i] & amount != 0 =>
            {
                amount
            }
            ld_ir::Effect::Add { amount, .. } | ld_ir::Effect::Subtract { amount, .. } => {
                all & !((1u16 << amount.trailing_zeros()) - 1)
            }
            ld_ir::Effect::Set { .. } | ld_ir::Effect::Toggle { .. } => all,
        }
    };
    // The pieces of each variable: its bits, joined where one change spans several.
    let mut pieces: Vec<Vec<u16>> = disc
        .variables
        .iter()
        .map(|v| {
            let all = u16::MAX >> (v.values.max(2) - 1).leading_zeros();
            if !v.values.is_power_of_two() {
                return vec![all];
            }
            (0..16)
                .map(|b| 1u16 << b)
                .filter(|b| all & b != 0)
                .collect()
        })
        .collect();
    for e in effects() {
        let Some(&i) = index.get(&e.variable()) else {
            continue;
        };
        if matches!(e, ld_ir::Effect::Set { .. }) {
            continue;
        }
        let mask = changes(e, i);
        let (joined, rest): (Vec<u16>, Vec<u16>) = pieces[i].iter().partition(|&&p| p & mask != 0);
        if joined.len() > 1 {
            pieces[i] = rest;
            pieces[i].push(joined.iter().fold(0, |a, b| a | b));
        }
    }
    // Every piece, numbered: its variable and bits.
    let all: Vec<(usize, u16)> = pieces
        .iter()
        .enumerate()
        .flat_map(|(i, list)| list.iter().map(move |&p| (i, p)))
        .collect();
    let piece_of = |i: usize, bits: u16| -> Vec<usize> {
        all.iter()
            .enumerate()
            .filter(|(_, (v, p))| *v == i && p & bits != 0)
            .map(|(k, _)| k)
            .collect()
    };
    let values_of = |k: usize| -> u64 {
        let (i, p) = all[k];
        if pieces[i].len() == 1 {
            u64::from(disc.variables[i].values)
        } else {
            1 << p.count_ones()
        }
    };
    // The pieces each button changes together, other than each to a constant.
    let mut pairs: Vec<(u64, usize, usize)> = Vec::new();
    for scene in &disc.scenes {
        for b in &scene.buttons {
            let effects = &b.action.effects;
            if effects
                .iter()
                .all(|e| matches!(e, ld_ir::Effect::Set { .. }))
            {
                continue;
            }
            let changed: Vec<usize> = effects
                .iter()
                .filter_map(|e| {
                    let &i = index.get(&e.variable())?;
                    let bits = match e {
                        ld_ir::Effect::Set { .. } => u16::MAX,
                        e => changes(e, i),
                    };
                    Some(piece_of(i, bits))
                })
                .flatten()
                .collect();
            for (n, &a) in changed.iter().enumerate() {
                for &b in &changed[..n] {
                    if a != b && disc.variables[all[a].0].life == disc.variables[all[b].0].life {
                        pairs.push((values_of(a) * values_of(b), a.min(b), a.max(b)));
                    }
                }
            }
            // What a button steps is tied to the other variables it is shown for: the
            // tree rises only with the pressure above the balance, so play never
            // gives some of their values together.
            let Some(when) = &b.when else {
                continue;
            };
            let mut read = Vec::new();
            condition_bits(when, &mut read);
            let stepped = effects
                .iter()
                .filter(|e| !matches!(e, ld_ir::Effect::Set { .. }))
                .filter_map(|e| {
                    let &i = index.get(&e.variable())?;
                    Some(piece_of(i, changes(e, i)))
                })
                .flatten();
            for a in stepped {
                for &(variable, bits) in &read {
                    let Some(&i) = index.get(&variable) else {
                        continue;
                    };
                    if i == all[a].0
                        || !kept_alike(&disc.variables[i].life, &disc.variables[all[a].0].life)
                    {
                        continue;
                    }
                    for b in piece_of(i, bits) {
                        pairs.push((values_of(a) * values_of(b), a.min(b), a.max(b)));
                    }
                }
            }
        }
    }
    pairs.sort_unstable();
    pairs.dedup();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut parent: Vec<usize> = (0..all.len()).collect();
    let mut values: Vec<u64> = (0..all.len()).map(values_of).collect();
    let merge = |parent: &mut [usize], values: &mut [u64], a: usize, b: usize, bound: bool| {
        let (a, b) = (root(parent, a), root(parent, b));
        if a != b && (!bound || values[a] * values[b] <= MOST_JOINT_VALUES) {
            let (low, high) = (a.min(b), a.max(b));
            parent[high] = low;
            values[low] *= values[high];
        }
    };
    for &(_, a, b) in &pairs {
        merge(&mut parent, &mut values, a, b, true);
    }
    // The pieces of a variable merged with no other's are one again.
    let mut alone: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for k in 0..all.len() {
        let r = root(&mut parent, k);
        let only = (0..all.len()).all(|j| root(&mut parent, j) != r || all[j].0 == all[k].0);
        if only {
            alone.entry(all[k].0).or_default().push(k);
        }
    }
    for list in alone.values() {
        for &k in &list[1..] {
            merge(&mut parent, &mut values, list[0], k, false);
        }
    }
    let mut groups: BTreeMap<usize, Component> = BTreeMap::new();
    for (k, &(i, piece)) in all.iter().enumerate() {
        let v = &disc.variables[i];
        let Some(f) = allocation.field(v.id) else {
            continue;
        };
        let r = root(&mut parent, k);
        let c = groups.entry(r).or_insert_with(|| Component {
            bits: [0; GPRMS as usize],
            scenes: match &v.life {
                Life::Local(list) => Some(list.iter().copied().collect()),
                Life::Game | Life::Progress => None,
            },
        });
        c.bits[usize::from(f.gprm)] |= (piece << f.offset) & f.mask();
    }
    groups.into_values().collect()
}

/// Whether variables of these lives are kept in the same scenes: for the whole game
/// (in save codes or not), or over the same list.
fn kept_alike(a: &Life, b: &Life) -> bool {
    match (a, b) {
        (Life::Local(a), Life::Local(b)) => a == b,
        (Life::Local(_), _) | (_, Life::Local(_)) => false,
        _ => true,
    }
}

/// Adds to `into` each variable `condition` reads, with the bits of its value it reads.
fn condition_bits(condition: &Condition, into: &mut Vec<(VariableId, u16)>) {
    match condition {
        Condition::Compare { variable, .. } => into.push((*variable, u16::MAX)),
        Condition::AnyBits { variable, mask } => into.push((*variable, *mask)),
        Condition::And(list) | Condition::Or(list) => {
            for c in list {
                condition_bits(c, into);
            }
        }
        Condition::Not(c) => condition_bits(c, into),
    }
}

/// The variables kept for the whole game (in save codes or not), and those kept over
/// all of `scenes` and more (the island's match, kept for a visit).
fn around<'d>(
    disc: &'d Disc,
    scenes: &'d BTreeSet<SceneId>,
) -> impl Iterator<Item = VariableId> + 'd {
    disc.variables
        .iter()
        .filter(|v| match &v.life {
            Life::Local(list) => {
                let list: BTreeSet<SceneId> = list.iter().copied().collect();
                list.is_superset(scenes) && list.len() > scenes.len()
            }
            Life::Game | Life::Progress => true,
        })
        .map(|v| v.id)
}

/// The variables kept only in some scenes (local to them, so reset whenever play
/// enters them from elsewhere) that only scenes of `region` use, but not every scene
/// they are kept in: an age's own puzzles, or a panel's controls each shown on a
/// close-up of its own. They are in groups: two variables a scene uses are in one
/// group. A variable that the scenes of one group alone change, and others only read
/// (a flag that a dial is at some value, which another dial's close-up draws by), is
/// in no group: it summarises the group's variables, as one of its area's keys. Each
/// group comes with the scenes that use its variables; the groups are in the order of
/// their first variable.
fn own_groups(
    disc: &Disc,
    region: &BTreeSet<SceneId>,
) -> Vec<(BTreeSet<VariableId>, BTreeSet<SceneId>)> {
    let present: BTreeSet<SceneId> = disc.scenes.iter().map(|s| s.id).collect();
    let mut users: BTreeMap<VariableId, BTreeSet<SceneId>> = BTreeMap::new();
    let mut writers: BTreeMap<VariableId, BTreeSet<SceneId>> = BTreeMap::new();
    for scene in &disc.scenes {
        for v in used_in(scene) {
            users.entry(v).or_default().insert(scene.id);
        }
        for v in written_in(scene) {
            writers.entry(v).or_default().insert(scene.id);
        }
    }
    let own: BTreeSet<VariableId> = disc
        .variables
        .iter()
        .filter(|v| {
            let Life::Local(list) = &v.life else {
                return false;
            };
            let Some(users) = users.get(&v.id) else {
                return false;
            };
            users.is_subset(region)
                && list
                    .iter()
                    .any(|s| present.contains(s) && !users.contains(s))
        })
        .map(|v| v.id)
        .collect();
    // The variables some scenes change and others only read, which may summarise a
    // group: left out of the groups while the scenes that change each lie in one.
    let mut summaries: BTreeSet<VariableId> = own
        .iter()
        .filter(|v| {
            let written = writers.get(v).cloned().unwrap_or_default();
            !written.is_empty() && !users[v].is_subset(&written)
        })
        .copied()
        .collect();
    loop {
        let grouped: BTreeSet<VariableId> = own.difference(&summaries).copied().collect();
        let mut groups: Vec<(BTreeSet<VariableId>, BTreeSet<SceneId>)> = Vec::new();
        for scene in disc.scenes.iter().filter(|s| region.contains(&s.id)) {
            let used: BTreeSet<VariableId> =
                used_in(scene).intersection(&grouped).copied().collect();
            if used.is_empty() {
                continue;
            }
            let mut merged = (used, BTreeSet::from([scene.id]));
            groups.retain(|(variables, scenes)| {
                if variables.is_disjoint(&merged.0) {
                    return true;
                }
                merged.0.extend(variables);
                merged.1.extend(scenes);
                false
            });
            groups.push(merged);
        }
        let apart: Vec<VariableId> = summaries
            .iter()
            .filter(|v| {
                let written = &writers[v];
                !groups.iter().any(|(_, scenes)| written.is_subset(scenes))
            })
            .copied()
            .collect();
        if apart.is_empty() {
            groups.sort_by_key(|(variables, _)| variables.first().copied());
            return groups;
        }
        for v in apart {
            summaries.remove(&v);
        }
    }
}

/// Whether play can go from each of `scenes` to every other through them alone, by
/// the buttons that lead from one to another, whatever their conditions.
fn connected(by_id: &BTreeMap<SceneId, &Scene>, scenes: &BTreeSet<SceneId>) -> bool {
    let Some(&first) = scenes.first() else {
        return true;
    };
    let reach = |forward: bool| {
        let mut seen = BTreeSet::from([first]);
        let mut queue = vec![first];
        while let Some(at) = queue.pop() {
            for &s in scenes {
                let (from, to) = if forward { (at, s) } else { (s, at) };
                let leads = by_id
                    .get(&from)
                    .is_some_and(|scene| scene.buttons.iter().any(|b| b.action.go_to == Some(to)));
                if leads && seen.insert(s) {
                    queue.push(s);
                }
            }
        }
        seen.len() == scenes.len()
    };
    reach(true) && reach(false)
}

/// The scenes outside `in_regions` that keep state of their own, in groups: the
/// scenes of each variable local to some of them, two variables local to a scene
/// being in one group. A variable kept also in some of `in_areas` (kept for a whole
/// visit of the island, say) makes no group. The groups are in the order of their
/// first scene.
fn keeping_their_own(
    disc: &Disc,
    in_regions: &BTreeSet<SceneId>,
    in_areas: &BTreeSet<SceneId>,
) -> Vec<BTreeSet<SceneId>> {
    let ours: BTreeSet<SceneId> = disc.scenes.iter().map(|s| s.id).collect();
    let mut groups: Vec<BTreeSet<SceneId>> = Vec::new();
    for v in &disc.variables {
        let Life::Local(list) = &v.life else {
            continue;
        };
        let mut merged: BTreeSet<SceneId> = list
            .iter()
            .filter(|s| ours.contains(s) && !in_regions.contains(s))
            .copied()
            .collect();
        if merged.is_empty() || !merged.is_disjoint(in_areas) {
            continue;
        }
        groups.retain(|scenes| {
            if scenes.is_disjoint(&merged) {
                return true;
            }
            merged.extend(scenes);
            false
        });
        groups.push(merged);
    }
    groups.sort_by_key(|scenes| scenes.first().copied());
    groups
}

/// The variables kept for the whole game or in save codes that `disc`'s scenes use,
/// but for `shared`, in groups: two variables a scene uses are in one group. Each
/// group comes with the scenes that use its variables; the groups are in the order of
/// their first variable.
fn groups(
    disc: &Disc,
    shared: &BTreeSet<VariableId>,
) -> Vec<(BTreeSet<VariableId>, BTreeSet<SceneId>)> {
    let kept: BTreeSet<VariableId> = disc
        .variables
        .iter()
        .filter(|v| !matches!(v.life, Life::Local(_)) && !shared.contains(&v.id))
        .map(|v| v.id)
        .collect();
    let mut groups: Vec<(BTreeSet<VariableId>, BTreeSet<SceneId>)> = Vec::new();
    for scene in &disc.scenes {
        let used: BTreeSet<VariableId> = used_in(scene).intersection(&kept).copied().collect();
        if used.is_empty() {
            continue;
        }
        let mut merged = (used, BTreeSet::from([scene.id]));
        groups.retain(|(variables, scenes)| {
            if variables.is_disjoint(&merged.0) {
                return true;
            }
            merged.0.extend(variables);
            merged.1.extend(scenes);
            false
        });
        groups.push(merged);
    }
    groups.sort_by_key(|(variables, _)| variables.first().copied());
    groups
}

/// The most program chains a titleset's menu domain holds: the menus of a titleset
/// while the disc is explored before it is pruned.
const MAX_MENU_CHAINS: usize = 32_767;

/// Compiles `disc` as [`ld_compile::compile`] does and checks the program with
/// `options`, the codes of [`checkpoint_codes`] added to those it types and the state
/// taken apart by components as [`component_options`] says, then compiles it again
/// without what the check found no play reaches, until nothing is left out:
///
/// - the looks of a scene that no play shows, while other looks of it are shown
///   (`unused_menu`);
/// - the scenes of the disc that no play reaches at all (`unreachable_menu`), with the
///   buttons that lead to them, other than the entry and the checkpoints.
///
/// The exploration by components stands for every state play reaches, and perhaps
/// more: a menu it reaches is kept whether or not play is found that shows it, and
/// those without are reported as allowed (`unconfirmed_menu`). Play is looked for
/// (the witness search of [`check_confirming`]) only in the last round, whose report is
/// returned: the others need only which menus the exploration reached.
///
/// The disc's own screens (the code and pages screens, the keypads and the loader)
/// are kept whole, as their menus follow from codes and pages the exploration samples:
/// their unused menus are reported as allowed. So are a scene's chains of commands
/// that no play enters, the far ends of tests that never pass, which go only with the
/// looks. If the exploration stops at its bound,
/// nothing is pruned and the unreached menus are reported as allowed too: states may
/// be missing.
///
/// A disc whose menus fit `limits` only once pruned (a scene with more looks than a
/// titleset holds, or whose clips could take more bytes than a titleset's menus hold,
/// before the looks no play shows are left out) is compiled for the exploration with
/// titlesets as large as a menu domain can be and no bound on their bytes, which change
/// only where the menus are placed, and its last round compiles it under `limits`. If no round can
/// prune more and it still does not fit, the error is `limits`'.
pub fn compile_pruned(
    disc: &Disc,
    overrides: &AdjacencyOverrides,
    standard: VideoStandard,
    limits: &Limits,
    options: &Options,
) -> Result<Pruned, CompileError> {
    let mut options = options.clone();
    options.codes.extend(checkpoint_codes(disc));
    // The disc's own scenes: the screens added around them have as many menus as the
    // layout needs, which differs between `exploring` and `limits`, so they are not
    // counted among those pruned.
    let ours: BTreeSet<SceneId> = disc.scenes.iter().map(|s| s.id).collect();
    let mut disc = disc.clone();
    let mut keep = KeptLooks::default();
    let mut scenes_pruned = BTreeSet::new();
    let mut first_menus = None;
    let mut menus_before = BTreeMap::new();
    let mut rounds = 0;
    let exploring = Limits {
        menus_per_titleset: limits.menus_per_titleset.max(MAX_MENU_CHAINS),
        titlesets: limits.titlesets.max(Limits::NATIVE.titlesets),
        menu_vob_bytes: u64::MAX,
        ..*limits
    };
    loop {
        rounds += 1;
        // Under `limits` if the menus fit, else under `exploring`, keeping why not.
        let (program, too_many) = match compile_keeping(&disc, overrides, standard, limits, &keep) {
            Ok(program) => (program, None),
            Err(
                e @ (CompileError::TooManyMenus { .. }
                | CompileError::SceneTooLarge { .. }
                | CompileError::ClipsTooLarge { .. }),
            ) if exploring != *limits => (
                compile_keeping(&disc, overrides, standard, &exploring, &keep)?,
                Some(e),
            ),
            Err(e) => return Err(e),
        };
        // A round under `exploring` is never the last while it prunes something.
        let ends = |p: &Plan| {
            p.bounded || p.prunes_nothing(&keep) || (too_many.is_none() && rounds >= MAX_ROUNDS)
        };
        // The witness search is made only in the round that prunes nothing more: the
        // others need only which menus the exploration reached.
        let mut plan = None;
        let mut report = check_confirming(
            &program,
            &component_options(&disc, limits, &options)?,
            |report| {
                let p = Plan::of(&disc, &program, &keep, report);
                let last = too_many.is_none() && ends(&p);
                plan = Some(p);
                last
            },
        );
        let plan = plan.expect("the check gives its report to plan from");
        let (allowed, findings): (Vec<Finding>, Vec<Finding>) =
            std::mem::take(&mut report.findings)
                .into_iter()
                .partition(|f| plan.allows(&program, f));
        report.findings = findings;
        report.allowed.extend(allowed);
        report.allowed.sort();
        let menus = program
            .menus()
            .filter(|(_, m)| ours.contains(&m.scene))
            .count();
        let first = *first_menus.get_or_insert(menus);
        if menus_before.is_empty() {
            for (_, m) in program.menus() {
                *menus_before.entry(m.scene).or_insert(0) += 1;
            }
        }
        if ends(&plan) {
            if let Some(e) = too_many {
                return Err(e);
            }
            return Ok(Pruned {
                disc,
                program,
                report,
                menus_pruned: first - menus,
                menus_before,
                scenes_pruned: scenes_pruned.into_iter().collect(),
                rounds,
            });
        }
        keep = plan.kept;
        drop_scenes(&mut disc, &plan.unreachable);
        for scene in &plan.unreachable {
            keep.0.remove(scene);
        }
        scenes_pruned.extend(plan.unreachable);
    }
}

/// What a round of [`compile_pruned`] leaves out, from the check of its program.
struct Plan {
    /// Whether the exploration stopped at its bound.
    bounded: bool,
    /// The disc's scenes.
    ours: BTreeSet<SceneId>,
    /// The looks to keep of each scene, those no play shows left out.
    kept: KeptLooks,
    /// The scenes no play reaches, to leave out.
    unreachable: BTreeSet<SceneId>,
}

impl Plan {
    fn of(disc: &Disc, program: &CompiledDisc, keep: &KeptLooks, report: &Report) -> Plan {
        // The bound counts whether or not the options allow stopping at it.
        let bounded = report
            .findings
            .iter()
            .chain(&report.allowed)
            .any(|f| f.kind() == FindingKind::StateBound);
        let ours: BTreeSet<SceneId> = disc.scenes.iter().map(|s| s.id).collect();
        let mut plan = Plan {
            bounded,
            ours,
            kept: keep.clone(),
            unreachable: BTreeSet::new(),
        };
        let failing = || report.findings.iter().filter(|f| !plan.allows(program, f));
        let unused: BTreeSet<SceneId> = failing()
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
        let unreachable: BTreeSet<SceneId> = failing()
            .filter_map(|f| match *f {
                Finding::UnreachableMenu { scene, .. }
                    if plan.ours.contains(&scene)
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
        plan.kept = kept;
        plan.unreachable = unreachable;
        plan
    }

    /// Whether the round leaves out nothing more than `keep` does.
    fn prunes_nothing(&self, keep: &KeptLooks) -> bool {
        self.kept == *keep && self.unreachable.is_empty()
    }

    /// Whether finding `f` is left as allowed: the screens' unused menus and the
    /// chains of commands no play enters, the menus reached with no play found, and
    /// with a bound, every menu not reached.
    fn allows(&self, program: &CompiledDisc, f: &Finding) -> bool {
        match *f {
            Finding::UnusedMenu { menu, scene } => {
                self.bounded
                    || !self.ours.contains(&scene)
                    || program.menu(menu).is_some_and(|m| !m.is_shown())
            }
            Finding::UnreachableMenu { .. } => self.bounded,
            Finding::UnconfirmedMenu { .. } => true,
            _ => false,
        }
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
