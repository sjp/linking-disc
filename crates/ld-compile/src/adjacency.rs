//! Arrow-key navigation between the buttons of a scene.
//!
//! See `docs/adjacency.md` for the heuristic, the connectivity fix-up and the override
//! file. All arithmetic is on integers and every choice ends in a tie-break on IDs, so
//! the same scene always gives the same layout.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ld_ir::{ButtonHint, ButtonId, Disc, Scene, SceneId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// An arrow key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    /// Up.
    Up,
    /// Down.
    Down,
    /// Left.
    Left,
    /// Right.
    Right,
}

impl Direction {
    /// Every direction, in the order ties are broken in.
    pub const ALL: [Direction; 4] = [
        Direction::Up,
        Direction::Down,
        Direction::Left,
        Direction::Right,
    ];

    /// The lower-case name, as used in the override file.
    pub const fn name(self) -> &'static str {
        match self {
            Direction::Up => "up",
            Direction::Down => "down",
            Direction::Left => "left",
            Direction::Right => "right",
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The button each arrow key moves to from one button. `None` means the key does
/// nothing (the selection stays where it is).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Links {
    /// Where up goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up: Option<ButtonId>,
    /// Where down goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub down: Option<ButtonId>,
    /// Where left goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<ButtonId>,
    /// Where right goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<ButtonId>,
}

impl Links {
    /// Where `direction` goes.
    pub const fn get(&self, direction: Direction) -> Option<ButtonId> {
        match direction {
            Direction::Up => self.up,
            Direction::Down => self.down,
            Direction::Left => self.left,
            Direction::Right => self.right,
        }
    }

    fn slot(&mut self, direction: Direction) -> &mut Option<ButtonId> {
        match direction {
            Direction::Up => &mut self.up,
            Direction::Down => &mut self.down,
            Direction::Left => &mut self.left,
            Direction::Right => &mut self.right,
        }
    }

    /// The buttons the links go to, in direction order, with repeats.
    fn targets(&self) -> impl Iterator<Item = ButtonId> + '_ {
        Direction::ALL.into_iter().filter_map(|d| self.get(d))
    }
}

/// The arrow-key navigation of one scene: the button selected on entry, and where each
/// arrow key goes from each button. Every button can reach every other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adjacency {
    /// The button selected when the scene is entered.
    pub default: ButtonId,
    /// The links of every button of the scene, by button ID.
    pub links: BTreeMap<ButtonId, Links>,
}

impl Adjacency {
    /// Where `direction` goes from `button`, if anywhere.
    pub fn neighbour(&self, button: ButtonId, direction: Direction) -> Option<ButtonId> {
        self.links.get(&button).and_then(|l| l.get(direction))
    }

    /// The buttons that can be reached from `start` by arrow keys, `start` included.
    pub fn reachable_from(&self, start: ButtonId) -> BTreeSet<ButtonId> {
        let mut seen = BTreeSet::from([start]);
        let mut todo = vec![start];
        while let Some(b) = todo.pop() {
            for t in self.links.get(&b).into_iter().flat_map(Links::targets) {
                if seen.insert(t) {
                    todo.push(t);
                }
            }
        }
        seen
    }

    /// The buttons from which `goal` can be reached by arrow keys, `goal` included.
    fn reaching(&self, goal: ButtonId) -> BTreeSet<ButtonId> {
        let mut seen = BTreeSet::from([goal]);
        loop {
            let before = seen.len();
            for (&b, links) in &self.links {
                if links.targets().any(|t| seen.contains(&t)) {
                    seen.insert(b);
                }
            }
            if seen.len() == before {
                return seen;
            }
        }
    }

    /// Whether every button can be reached from every other by arrow keys.
    pub fn is_strongly_connected(&self) -> bool {
        let n = self.links.len();
        self.reachable_from(self.default).len() == n && self.reaching(self.default).len() == n
    }
}

/// Hand-written adjustments to the layout of one scene.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneOverrides {
    /// The button selected on entry, instead of the heuristic's choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<ButtonId>,
    /// Links to set, by the button they start from. A direction left out is laid out
    /// as usual.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<ButtonId, Links>,
}

/// The override file of one disc: hand-written adjustments by scene ID.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdjacencyOverrides {
    /// The overrides of each scene that has any.
    pub scenes: BTreeMap<SceneId, SceneOverrides>,
}

impl AdjacencyOverrides {
    /// Reads an override file. IDs are checked against the disc by [`layout_disc`].
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}

/// Why a scene could not be laid out.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum LayoutError {
    /// The scene has no buttons to navigate between.
    #[error("{0} has no buttons")]
    NoButtons(SceneId),
    /// The overrides name a scene the disc does not have.
    #[error("adjacency overrides name {0}, which is not on the disc")]
    UnknownScene(SceneId),
    /// The overrides of a scene name a button the scene does not have.
    #[error("adjacency overrides of {scene} name {button}, which is not in the scene")]
    UnknownButton {
        /// The scene.
        scene: SceneId,
        /// The unknown button.
        button: ButtonId,
    },
    /// The overrides take every direction that could join the buttons up.
    #[error("the overrides of {0} leave no direction free to join all of its buttons")]
    Disconnected(SceneId),
}

/// Lays out the arrow-key navigation of a scene with no overrides.
pub fn layout(scene: &Scene) -> Result<Adjacency, LayoutError> {
    layout_with(scene, &SceneOverrides::default())
}

/// Lays out the arrow-key navigation of every scene of a disc, applying `overrides`.
/// Overrides that name a scene or a button the disc does not have are an error.
pub fn layout_disc(
    disc: &Disc,
    overrides: &AdjacencyOverrides,
) -> Result<BTreeMap<SceneId, Adjacency>, LayoutError> {
    if let Some(&id) = overrides
        .scenes
        .keys()
        .find(|&&id| disc.scene(id).is_none())
    {
        return Err(LayoutError::UnknownScene(id));
    }
    let none = SceneOverrides::default();
    disc.scenes
        .iter()
        .map(|scene| {
            let o = overrides.scenes.get(&scene.id).unwrap_or(&none);
            Ok((scene.id, layout_with(scene, o)?))
        })
        .collect()
}

/// Lays out the arrow-key navigation of a scene, applying `overrides`. Overrides that
/// name a button the scene does not have are an error.
pub fn layout_with(scene: &Scene, overrides: &SceneOverrides) -> Result<Adjacency, LayoutError> {
    let centres: BTreeMap<ButtonId, Point> = scene
        .buttons
        .iter()
        .map(|b| (b.id, Point::centre(scene, b.rect)))
        .collect();
    check_overrides(scene.id, &centres, overrides)?;

    let default = match overrides.default {
        Some(id) => id,
        None => default_button(scene).ok_or(LayoutError::NoButtons(scene.id))?,
    };

    let hints: BTreeMap<ButtonId, ButtonHint> =
        scene.buttons.iter().map(|b| (b.id, b.hint)).collect();
    let mut links = BTreeMap::new();
    let mut overridden = BTreeSet::new();
    for (&id, &from) in &centres {
        let fixed = overrides.links.get(&id).copied().unwrap_or_default();
        let mut l = Links::default();
        for d in Direction::ALL {
            if fixed.get(d).is_some() {
                overridden.insert((id, d));
            }
            *l.slot(d) = fixed
                .get(d)
                .or_else(|| nearest_turn(id, from, d, &centres, &hints))
                .or_else(|| nearest_in_cone(id, from, d, &centres));
        }
        links.insert(id, l);
    }

    let mut adjacency = Adjacency { default, links };
    join_up(scene.id, &mut adjacency, &centres, &overridden)?;
    Ok(adjacency)
}

fn check_overrides(
    scene: SceneId,
    centres: &BTreeMap<ButtonId, Point>,
    overrides: &SceneOverrides,
) -> Result<(), LayoutError> {
    let named = overrides.default.into_iter().chain(
        overrides
            .links
            .iter()
            .flat_map(|(&from, l)| std::iter::once(from).chain(l.targets())),
    );
    for button in named {
        if !centres.contains_key(&button) {
            return Err(LayoutError::UnknownButton { scene, button });
        }
    }
    Ok(())
}

/// The centre of a button, doubled so that it stays an integer, after clamping the
/// button to the still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Point {
    x: i64,
    y: i64,
}

impl Point {
    fn centre(scene: &Scene, rect: ld_ir::SourceRect) -> Point {
        let w = i64::from(scene.source_size.width);
        let h = i64::from(scene.source_size.height);
        let cx = |v: i32| i64::from(v).clamp(0, w);
        let cy = |v: i32| i64::from(v).clamp(0, h);
        Point {
            x: cx(rect.left) + cx(rect.right),
            y: cy(rect.top) + cy(rect.bottom),
        }
    }

    /// How far `to` lies in `direction` from `self`, and how far off to the side.
    fn offset(self, to: Point, direction: Direction) -> (i64, i64) {
        let (dx, dy) = (to.x - self.x, to.y - self.y);
        match direction {
            Direction::Up => (-dy, dx.abs()),
            Direction::Down => (dy, dx.abs()),
            Direction::Left => (-dx, dy.abs()),
            Direction::Right => (dx, dy.abs()),
        }
    }
}

/// The cost of moving by `(along, side)`: the distance along the key plus twice the
/// distance off to the side.
fn cost((along, side): (i64, i64)) -> i64 {
    along.abs() + 2 * side
}

/// The nearest other button whose centre lies within 45° either side of `direction`.
fn nearest_in_cone(
    id: ButtonId,
    from: Point,
    direction: Direction,
    centres: &BTreeMap<ButtonId, Point>,
) -> Option<ButtonId> {
    centres
        .iter()
        .filter(|&(&other, _)| other != id)
        .filter_map(|(&other, &to)| {
            let (along, side) = from.offset(to, direction);
            (along > 0 && side <= along).then_some((cost((along, side)), along, other))
        })
        .min()
        .map(|(_, _, other)| other)
}

/// The nearest turn button in `direction` from a button that is not a turn: for Left,
/// the nearest `left` button whose centre lies to the left, whether or not within the
/// 90° cone, by [`cost`] and then ID; for Right, the same with `right` buttons. Up and
/// Down, and keys pressed on a turn button, have none.
fn nearest_turn(
    id: ButtonId,
    from: Point,
    direction: Direction,
    centres: &BTreeMap<ButtonId, Point>,
    hints: &BTreeMap<ButtonId, ButtonHint>,
) -> Option<ButtonId> {
    let turn = match direction {
        Direction::Left => ButtonHint::Left,
        Direction::Right => ButtonHint::Right,
        Direction::Up | Direction::Down => return None,
    };
    if matches!(hints[&id], ButtonHint::Left | ButtonHint::Right) {
        return None;
    }
    centres
        .iter()
        .filter(|&(&other, _)| other != id && hints[&other] == turn)
        .filter_map(|(&other, &to)| {
            let (along, side) = from.offset(to, direction);
            (along > 0).then_some((cost((along, side)), along, other))
        })
        .min()
        .map(|(_, _, other)| other)
}

/// The button selected on entry: the `forward` button nearest the centre of the still,
/// or the button nearest the centre if none is `forward`; ties go to the lower ID.
fn default_button(scene: &Scene) -> Option<ButtonId> {
    let middle = Point {
        x: i64::from(scene.source_size.width),
        y: i64::from(scene.source_size.height),
    };
    let distance = |b: &ld_ir::Button| {
        let c = Point::centre(scene, b.rect);
        ((c.x - middle.x).pow(2) + (c.y - middle.y).pow(2), b.id)
    };
    let forward = scene
        .buttons
        .iter()
        .filter(|b| b.hint == ButtonHint::Forward)
        .map(distance)
        .min();
    forward
        .or_else(|| scene.buttons.iter().map(distance).min())
        .map(|(_, id)| id)
}

/// Adds links until every button can reach every other.
///
/// While some button cannot be reached from the default button, it links a reached
/// button to an unreached one; then, while some button cannot get back to the default
/// button, it links such a button to one that can. Each link joins at least one more
/// button. It goes in a free direction if there is one, choosing the cheapest
/// candidate: first those in the direction's 90° cone, then those on its side of the
/// button, then any, by [`cost`] and then by the IDs and direction.
///
/// If every direction of the buttons it could start from is taken, it replaces a link
/// that is neither overridden nor on the first-found path from the default button to
/// any button, so nothing already reached is lost. Such a link always exists unless
/// overrides take them all.
fn join_up(
    scene: SceneId,
    adjacency: &mut Adjacency,
    centres: &BTreeMap<ButtonId, Point>,
    overridden: &BTreeSet<(ButtonId, Direction)>,
) -> Result<(), LayoutError> {
    loop {
        let reached = adjacency.reachable_from(adjacency.default);
        let (from_set, to_set): (Vec<ButtonId>, Vec<ButtonId>) = if reached.len() < centres.len() {
            let rest = centres.keys().filter(|b| !reached.contains(b));
            (reached.iter().copied().collect(), rest.copied().collect())
        } else {
            let back = adjacency.reaching(adjacency.default);
            if back.len() == centres.len() {
                return Ok(());
            }
            let rest = centres.keys().filter(|b| !back.contains(b));
            (rest.copied().collect(), back.into_iter().collect())
        };

        let tree = search_tree(adjacency);
        let mut best = None;
        for &from in &from_set {
            for d in Direction::ALL {
                let replaces = adjacency.links[&from].get(d).is_some();
                if replaces && (overridden.contains(&(from, d)) || tree.contains(&(from, d))) {
                    continue;
                }
                for &to in &to_set {
                    let (along, side) = centres[&from].offset(centres[&to], d);
                    let tier = if along > 0 && side <= along {
                        0
                    } else if along > 0 {
                        1
                    } else {
                        2
                    };
                    let key = (replaces, tier, cost((along, side)), from, d, to);
                    if best.is_none_or(|b| key < b) {
                        best = Some(key);
                    }
                }
            }
        }
        let Some((_, _, _, from, d, to)) = best else {
            return Err(LayoutError::Disconnected(scene));
        };
        let links = adjacency.links.get_mut(&from).expect("from is a button");
        *links.slot(d) = Some(to);
    }
}

/// The links a breadth-first search from the default button first reaches each button
/// by, taking buttons in the order reached and their links in direction order.
fn search_tree(adjacency: &Adjacency) -> BTreeSet<(ButtonId, Direction)> {
    let mut seen = BTreeSet::from([adjacency.default]);
    let mut queue = std::collections::VecDeque::from([adjacency.default]);
    let mut tree = BTreeSet::new();
    while let Some(b) = queue.pop_front() {
        for d in Direction::ALL {
            if let Some(t) = adjacency.neighbour(b, d)
                && seen.insert(t)
            {
                tree.insert((b, d));
                queue.push_back(t);
            }
        }
    }
    tree
}
