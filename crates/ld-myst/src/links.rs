//! Links between ages, and the lowering of the whole game: every age lowered with its
//! state into one disc, with a link to another age a cut to the scene it arrives in.
//! `docs/lowering.md` (The whole game) describes the rules.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

use ld_ir::{Disc, Life, SceneId, Variable};
use ld_mohawk::Archive;

use crate::checkpoints::checkpoints;
use crate::lower_state::lower_with_links;
use crate::pages::pages;
use crate::{Error, Lowering, NavGraph, Stack};

/// Where a link (opcode 40) arrives, by its first argument, an index into the engine's
/// table of ages and start cards: the archive, the card and, for a card zoomed into,
/// the card its zoom out goes back to. Myst Island's library is a close view that
/// eight cards zoom into; after a link its zoom out goes to card 4329
/// (`docs/lowering.md`, Zoom). The intro (5), the credits (8) and the two trapped
/// endings (9 and 10) are not in the table.
pub const LINKS: [(u16, &str, u16, Option<u16>); 7] = [
    (0, "selen", 1282, None),
    (1, "stone", 2029, None),
    (2, "myst", 4396, Some(4329)),
    (3, "mechan", 6122, None),
    (4, "channel", 3137, None),
    (6, "dunny", 5038, None),
    (7, "myst", 4134, None),
];

/// The scene a link with first argument `age` arrives in, if it goes to one of `ages`.
pub(crate) fn link_target(age: u16, ages: &[&str]) -> Option<SceneId> {
    let &(_, stack, card, back) = LINKS.iter().find(|l| l.0 == age)?;
    ages.contains(&stack)
        .then(|| SceneId(back.map_or(0, |b| u32::from(b) << 16) | u32::from(card)))
}

/// One age to lower: its stack, its navigation graph from the card play starts on in
/// it, and its archive.
pub struct Age<'a, R> {
    pub stack: &'a Stack,
    pub graph: &'a NavGraph,
    pub archive: &'a mut Archive<R>,
}

/// The whole game lowered into one disc.
#[derive(Debug)]
pub struct Game {
    /// Every age's scenes, variables and buttons together, sorted by ID; play starts
    /// in the first age's start scene.
    pub disc: Disc,
    /// Each age's own lowering, in the order given: its scenes, the stills they show,
    /// made from the age's archive, and its report. A link to another age is a button
    /// to the scene it arrives in, which only the whole disc has.
    pub ages: Vec<Lowering>,
}

/// Lowers every age of `ages` with its state ([`lower_stack_with_state`]) into one
/// disc, which starts where the first age does.
///
/// A link (opcode 40) to an age of `ages` becomes a button to the scene the link
/// arrives in, with the effects of what runs before it and of the card's `EXIT`
/// script; a link to any other age is left, as by the lowering of one age. A button
/// whose link arrives in a scene the target age's lowering left out is dropped.
/// Scene IDs are card IDs, which the ages keep in blocks of their own, and variable
/// IDs keep the ages apart (`docs/lowering.md`, Variables). The save code's
/// checkpoints are each age's arrival scene, with every scene of the age in the
/// arrival's region, and the pages screens list the pages of every age.
///
/// Fails as [`lower_stack_with_state`] does, and if two ages have a scene with the
/// same ID or a variable with the same ID and different ranges.
///
/// [`lower_stack_with_state`]: crate::lower_stack_with_state
pub fn lower_game<R: Read + Seek>(ages: &mut [Age<'_, R>]) -> Result<Game, Error> {
    lower_game_with_movies(ages, &|_| false)
}

/// Lowers every age of `ages` into one disc as [`lower_game`] does, with the movies the
/// engine plays itself where `has_movie` says the source has them (by
/// [`movie_name`](crate::movie_name)): the opening on first play, and the fly-bys on
/// linking. Every link between the ages plays the linking sound of the age it goes to
/// first, and the opening and the fly-bys play only if their movies are there
/// (`docs/lowering.md`, Clips).
pub fn lower_game_with_movies<R: Read + Seek>(
    ages: &mut [Age<'_, R>],
    has_movie: &dyn Fn(&str) -> bool,
) -> Result<Game, Error> {
    let names: Vec<&str> = ages.iter().map(|a| a.stack.name.as_str()).collect();
    let mut lowered = Vec::new();
    for age in ages.iter_mut() {
        lowered.push(lower_with_links(age.stack, age.graph, age.archive, &names)?);
    }

    let mut scenes = Vec::new();
    let mut seen = BTreeSet::new();
    let mut variables: BTreeMap<_, Variable> = BTreeMap::new();
    // Each age numbers its music from 1; the disc numbers every age's after the last.
    let mut music = None;
    for lowering in &lowered {
        for scene in &lowering.disc.scenes {
            if !seen.insert(scene.id) {
                return Err(Error::SceneClash(scene.id));
            }
            let mut scene = scene.clone();
            let cues = scene
                .cue
                .iter_mut()
                .chain(scene.variants.iter_mut().filter_map(|v| v.cue.as_mut()));
            for cue in cues.filter(|c| c.music != 0) {
                cue.music += music.unwrap_or(0);
            }
            scenes.push(scene);
        }
        for v in &lowering.disc.variables {
            if v.id == crate::music::MUSIC {
                music = Some(music.unwrap_or(0) + v.values - 1);
                continue;
            }
            match variables.get_mut(&v.id) {
                None => {
                    variables.insert(v.id, v.clone());
                }
                Some(have) if have == v => {}
                Some(have) if have.values == v.values && have.initial == v.initial => {
                    match (&mut have.life, &v.life) {
                        (Life::Local(list), Life::Local(more)) => {
                            list.extend(more.iter().copied());
                            list.sort_unstable();
                            list.dedup();
                        }
                        _ => return Err(Error::VariableClash(v.id)),
                    }
                }
                Some(_) => return Err(Error::VariableClash(v.id)),
            }
        }
    }
    // Links into scenes no age kept.
    for scene in &mut scenes {
        scene
            .buttons
            .retain(|b| b.action.go_to.is_none_or(|to| seen.contains(&to)));
    }
    if let Some(music) = music {
        variables.insert(
            crate::music::MUSIC,
            Variable {
                id: crate::music::MUSIC,
                values: music + 1,
                initial: 0,
                life: Life::Game,
            },
        );
    }
    let mut opening = Vec::new();
    crate::clips::lower_links_and_opening(ages, &mut lowered, &mut scenes, &mut opening, has_movie);
    let variables: Vec<Variable> = variables.into_values().collect();
    let by_age: Vec<(&str, BTreeSet<SceneId>)> = names
        .iter()
        .zip(&lowered)
        .map(|(&name, l)| (name, l.disc.scenes.iter().map(|s| s.id).collect()))
        .collect();
    let checkpoints = checkpoints(&by_age, &variables);
    let pages = pages(&scenes, &variables);
    let entry = lowered.first().map(|l| l.disc.entry).ok_or(Error::NoAges)?;
    let mut disc = Disc {
        scenes,
        entry,
        variables,
        checkpoints,
        pages,
        opening,
    };
    disc.sort_by_id();
    Ok(Game {
        disc,
        ages: lowered,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_arrive_only_in_ages_on_the_disc() {
        let ages = ["myst", "stone"];
        assert_eq!(link_target(1, &ages), Some(SceneId(2029)));
        assert_eq!(link_target(2, &ages), Some(SceneId(4329 << 16 | 4396)));
        assert_eq!(link_target(7, &ages), Some(SceneId(4134)));
        assert_eq!(link_target(0, &ages), None);
        assert_eq!(link_target(5, &ages), None);
    }
}
