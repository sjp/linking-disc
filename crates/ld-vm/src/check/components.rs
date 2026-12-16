//! The exploration with the game's state taken apart by components
//! ([`Options::components`]).

use std::cell::Cell;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use ld_compile::{Command, CompiledDisc, GPRMS, MenuRef, Operand, ProgramRegister, SetOp};
use ld_ir::{Comparison, SceneId};

use super::hasher::{FastMap, FastSet};
use super::{Explorer, Finding, NO_BITS, Options, Parent, arrows};
use crate::machine::{Bits, Key, Provenance, State, Vm};

/// A key press: the node it is made in, the button selected and the key.
type Move = (usize, u32, Key);

/// How the exploration tells a node apart: the key of its state, and whether it is a
/// node of the save code's screens explored by save point (see [`Components::bounds`]).
type NodeKey = (State, bool);

/// Whether `scene` is one of the save code's screens, a symbol of the code.
fn is_code(scene: SceneId) -> bool {
    scene
        .0
        .checked_sub(SceneId::save_code(0).0)
        .is_some_and(|i| (i as usize) < SceneId::SAVE_CODE_SYMBOLS)
}

/// The values of the scene register that the save code's screens tell apart, as the
/// bounds between them in order, if they read it only by comparing it with constants
/// (to find the save point the scene names): a value's place among them tells as much
/// as the value. With them, the registers the screens read, one bit each. None if the
/// disc has no such screens, if they read the register some other way, or if the
/// screens of a symbol do not all have the same buttons (so that a way out of one is a
/// way out of each).
fn code_bounds(disc: &CompiledDisc) -> Option<(Vec<u16>, u16)> {
    let scene = ProgramRegister::Scene.gprm();
    let mut bounds = BTreeSet::new();
    let mut read = 0u16;
    let mut buttons_of = BTreeMap::new();
    for (_, menu) in disc.menus().filter(|(_, m)| is_code(m.scene)) {
        if !menu.buttons.is_empty()
            && *buttons_of.entry(menu.scene).or_insert(&menu.buttons) != &menu.buttons
        {
            return None;
        }
        let buttons = menu.buttons.iter().flat_map(|b| b.commands());
        for command in menu.pre.iter().chain(&menu.post).cloned().chain(buttons) {
            match command {
                Command::If { test, .. } => read |= 1 << test.gprm,
                Command::Set(set) => {
                    if set.op != SetOp::Mov {
                        read |= 1 << set.gprm;
                    }
                    if let Operand::Gprm(g) = set.operand {
                        read |= 1 << g;
                    }
                }
                Command::JumpMenu(_) => {}
            }
            match command {
                Command::If { test, .. } if test.gprm == scene => {
                    // The first value past each change of the test's outcome.
                    let (at, past) = (test.value, test.value.saturating_add(1));
                    match test.compare {
                        Comparison::Lt | Comparison::Ge => bounds.insert(at),
                        Comparison::Le | Comparison::Gt => bounds.insert(past),
                        Comparison::Eq | Comparison::Ne => bounds.insert(at) | bounds.insert(past),
                    };
                }
                Command::Set(set) if set.gprm == scene || set.operand == Operand::Gprm(scene) => {
                    return None;
                }
                _ => {}
            }
        }
    }
    (!buttons_of.is_empty()).then(|| (bounds.into_iter().collect(), read))
}

/// A component given a value: its index, the bits the value was chosen by, and the
/// value (the component's bits, the others 0).
type Given = (usize, Bits, Bits);

/// What a run of a key press needed of the components: each component it read, with
/// the bits it read and their values. Any state of the same node whose components
/// hold those values leads the same way.
type Needs = Rc<[Given]>;

/// The components a scene's menus keep, as their indices.
type Kept = Rc<[usize]>;

/// How a value of a component was first made: by a key press, made with what it
/// needed, from another value of the component if the press changed it in place.
#[derive(Clone, Debug)]
struct Made {
    at: Move,
    needs: Needs,
    from: Option<u32>,
}

/// The values a component's bits take, in the order met, each with how it was first
/// made (none for those first play gives).
#[derive(Default)]
struct Values {
    list: Vec<Bits>,
    index: FastMap<Bits, u32>,
    made: Vec<Option<Made>>,
}

/// A change a key press makes to a component's bits in place, for the values whose
/// bits `guard_mask` are `guard`: the bits of `keep` are kept, those of `flip` among
/// them flipped, and the others set to those of `constant`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Transform {
    guard_mask: Bits,
    guard: Bits,
    keep: Bits,
    flip: Bits,
    constant: Bits,
}

impl Transform {
    fn applies(&self, value: &Bits) -> bool {
        (0..GPRMS as usize).all(|g| value[g] & self.guard_mask[g] == self.guard[g])
    }

    fn apply(&self, value: &Bits) -> Bits {
        std::array::from_fn(|g| ((value[g] & self.keep[g]) ^ self.flip[g]) | self.constant[g])
    }
}

/// The values of a component that reach a node, as indices into the component's
/// values: in the order met, and as a set.
#[derive(Default)]
struct Reach {
    list: Vec<u32>,
    set: Vec<u64>,
}

impl Reach {
    /// Adds value `i`; false if it was there.
    fn insert(&mut self, i: u32) -> bool {
        let word = i as usize / 64;
        if self.set.len() <= word {
            self.set.resize(word + 1, 0);
        }
        let bit = 1 << (i % 64);
        if self.set[word] & bit != 0 {
            return false;
        }
        self.set[word] |= bit;
        self.list.push(i);
        true
    }

    /// Whether value `i` is there.
    fn contains(&self, i: u32) -> bool {
        self.set
            .get(i as usize / 64)
            .is_some_and(|word| word & 1 << (i % 64) != 0)
    }

    /// Whether every value of `other` is there.
    fn holds(&self, other: &Reach) -> bool {
        other
            .set
            .iter()
            .enumerate()
            .all(|(w, &word)| word & !self.set.get(w).copied().unwrap_or(0) == 0)
    }
}

/// How a run of a key press passes the values of a component on: those of the node it
/// was made in that its transform applies to (those holding the bits the run read as
/// it held them), changed by the transform, reach node `to`.
#[derive(Clone, Copy)]
struct Flow {
    to: u32,
    /// The transform's index among those met.
    transform: u32,
    /// How the values it changes were made, as an index among those kept, if it
    /// changes some.
    made: u32,
}

/// No index.
const NONE: u32 = u32::MAX;

/// How many of the flows last added from a node of a component are compared with a
/// new one before it is looked up among those known.
const RECENT_FLOWS: usize = 4;

/// What the exploration keeps for each node: the components its menu keeps, in
/// order, and for each of them the values that reach the node, the ways runs from it
/// pass them on, and the key presses from it whose runs read the component.
struct At {
    kept: Kept,
    reach: Vec<Reach>,
    flows: Vec<Vec<Flow>>,
    deps: Vec<Vec<Move>>,
}

impl At {
    fn new(kept: Kept) -> At {
        let n = kept.len();
        At {
            kept,
            reach: (0..n).map(|_| Reach::default()).collect(),
            flows: (0..n).map(|_| Vec::new()).collect(),
            deps: vec![Vec::new(); n],
        }
    }

    /// The place of component `c` among those kept.
    fn slot(&self, c: usize) -> Option<usize> {
        self.kept.binary_search(&c).ok()
    }
}

/// A move from one node to another, as some run of a key press made it.
#[derive(Clone, Debug)]
pub(super) struct Edge {
    pub button: u32,
    pub key: Key,
    pub needs: Needs,
    pub to: usize,
}

/// A key press made with some components given values.
#[derive(Clone)]
struct Run {
    /// The state it led to.
    next: State,
    /// The state it was made in, with the values given.
    input: State,
    provenance: Provenance,
    /// The original bits the run read: those its decisions depended on, and those the
    /// live bits of the state it led to are made from (other than kept in place).
    read: Bits,
    /// Whether it read dead bits, or left their values in live ones.
    dead_read: bool,
}

/// The most runs one key press may take with all the values of the components it
/// reads; past it, the exploration stops as at its bound.
const MOST_RUNS: usize = 1 << 20;

/// The most runs of a key press from a node to another that are kept, with different
/// needs, for the witness search to find its way.
const MOST_NEEDS: usize = 4;

/// The bits of a component that a key press's runs read, and the values of those bits
/// it was made for.
struct Read {
    mask: Bits,
    /// The values of the bits `taken` among the first `upto` values of the component
    /// that reach the press's node.
    made_for: FastSet<Bits>,
    taken: Bits,
    upto: u32,
    /// The place among the values that reach the press's node from which the press is
    /// still to be made again: those before were pressed, alike to one pressed, or
    /// had reached the node when its runs first read the component.
    next: u32,
    /// Whether it is in the queue of presses to make again.
    queued: bool,
}

/// What the exploration by components keeps besides the nodes.
pub(super) struct Components {
    /// The bits of each component.
    bits: Vec<Bits>,
    /// The bits of every component.
    all: Bits,
    /// The components each scene's menus keep.
    of_scene: FastMap<SceneId, Kept>,
    /// The components kept everywhere.
    everywhere: Kept,
    /// The values each component takes anywhere, for the witness search.
    values: Vec<Values>,
    /// The changes in place key presses make to each component, for the witness
    /// search.
    transforms: Vec<Vec<(Transform, Made)>>,
    known_transforms: FastSet<(usize, Transform)>,
    /// What each node keeps.
    at: Vec<At>,
    /// The transforms of the flows, and their indices.
    flow_transforms: Vec<Transform>,
    transform_index: FastMap<Transform, u32>,
    /// How the values that flows change were made.
    flow_made: Vec<Made>,
    /// The flows known: from a node, of a component, by a transform, to a node.
    known_flows: FastSet<(u32, u32, u32, u32)>,
    /// For each component and key press whose runs read it, the bits of it they read,
    /// and the values of it the press was made for: their bits read, and how many of
    /// the first values they are.
    read_by: FastMap<(usize, Move), Read>,
    /// The components and key presses whose runs read them, to make again with the
    /// component's new values.
    dirty: VecDeque<(usize, Move)>,
    /// The node of each key.
    node_of: FastMap<NodeKey, usize>,
    /// The values of the scene register the save code's screens tell apart, if they
    /// are explored by save point: each of their nodes is then told apart by the
    /// place of the scene register's value among these bounds rather than by the
    /// value, so that their screens are explored once for each save point (and value
    /// of what the code keeps) rather than once for each scene play was last in, and
    /// with every value that reaches them.
    bounds: Option<Vec<u16>>,
    /// Whether each node is one of the save code's screens explored by save point.
    by_save_point: Vec<bool>,
    /// The components those nodes keep: those in the registers the save code's
    /// screens read. Their ways out are not followed (see [`Explorer::enumerate`]), so
    /// no other values are needed there.
    code_kept: Kept,
    /// The moves from each node: for each key press and node it leads to, the first
    /// few runs with different needs.
    edges: Vec<Vec<Edge>>,
    known_edges: FastMap<(usize, u32, Key, usize), u8>,
    /// The values left to pass on, kept to be used again.
    work: Vec<(usize, u32)>,
}

fn and(a: &Bits, b: &Bits) -> Bits {
    std::array::from_fn(|g| a[g] & b[g])
}

fn or(a: &Bits, b: &Bits) -> Bits {
    std::array::from_fn(|g| a[g] | b[g])
}

fn without(a: &Bits, b: &Bits) -> Bits {
    std::array::from_fn(|g| a[g] & !b[g])
}

impl Components {
    /// The exploration by the components of `options`, if it has some.
    pub(super) fn new(disc: &CompiledDisc, options: &Options) -> Option<Components> {
        let components = &options.components;
        if components.is_empty() {
            return None;
        }
        let bits: Vec<Bits> = components.iter().map(|c| c.bits).collect();
        let all = bits.iter().fold(NO_BITS, |all, b| or(&all, b));
        let kept = |scene: Option<SceneId>| -> Kept {
            components
                .iter()
                .enumerate()
                .filter(|(_, c)| match (&c.scenes, scene) {
                    (None, _) => true,
                    (Some(list), Some(s)) => list.contains(&s),
                    (Some(_), None) => false,
                })
                .map(|(i, _)| i)
                .collect()
        };
        let scenes: BTreeSet<SceneId> = disc
            .menus()
            .map(|(_, m)| m.scene)
            .filter(|s| !s.is_screen())
            .collect();
        let of_scene = scenes.into_iter().map(|s| (s, kept(Some(s)))).collect();
        let n = components.len();
        let code = code_bounds(disc);
        let read = code.as_ref().map_or(0, |c| c.1);
        let code_kept = (0..n)
            .filter(|&c| (0..GPRMS as usize).any(|g| read & 1 << g != 0 && bits[c][g] != 0))
            .collect();
        Some(Components {
            bits,
            all,
            of_scene,
            everywhere: kept(None),
            values: (0..n).map(|_| Values::default()).collect(),
            transforms: vec![Vec::new(); n],
            known_transforms: FastSet::default(),
            at: Vec::new(),
            flow_transforms: Vec::new(),
            transform_index: FastMap::default(),
            flow_made: Vec::new(),
            known_flows: FastSet::default(),
            read_by: FastMap::default(),
            dirty: VecDeque::new(),
            node_of: FastMap::default(),
            bounds: code.map(|c| c.0),
            by_save_point: Vec::new(),
            code_kept,
            edges: Vec::new(),
            known_edges: FastMap::default(),
            work: Vec::new(),
        })
    }

    /// The bits of every component.
    pub(super) fn all(&self) -> Bits {
        self.all
    }
}

impl Explorer<'_, '_> {
    fn parts(&mut self) -> &mut Components {
        self.components.as_mut().expect("exploring by components")
    }

    fn parts_ref(&self) -> &Components {
        self.components.as_ref().expect("exploring by components")
    }

    fn scene_of(&self, state: &State) -> SceneId {
        self.vm
            .disc()
            .menu(state.menu)
            .expect("reached menus exist")
            .scene
    }

    /// The components the menu of `state` keeps: those of its scene, or for the
    /// disc's own screens those of the scene play was last in.
    fn kept(&self, state: &State) -> Kept {
        let parts = self.parts_ref();
        let scene = self.scene_of(state);
        let home = if scene.is_screen() {
            let number = state.registers.gprms[usize::from(ProgramRegister::Scene.gprm())];
            self.scene_of_number.get(&number).copied()
        } else {
            Some(scene)
        };
        match home.and_then(|s| parts.of_scene.get(&s)) {
            Some(kept) => Rc::clone(kept),
            None => Rc::clone(&parts.everywhere),
        }
    }

    /// The key of a node of the save code's screens explored by save point, given the
    /// key of its state: the scene register's value is taken as its place among the
    /// bounds.
    fn by_save_point(bounds: &[u16], mut key: State) -> NodeKey {
        let g = usize::from(ProgramRegister::Scene.gprm());
        let value = key.registers.gprms[g];
        key.registers.gprms[g] = bounds.partition_point(|&b| b <= value) as u16;
        (key, true)
    }

    /// Adds a node for `state`, told apart by `key` and reached as `parent` says, and
    /// queues it; none at the bound. A node of the save code's screens explored by
    /// save point keeps the components in the registers they read.
    fn add_node(&mut self, state: State, key: NodeKey, parent: Parent) -> Option<usize> {
        let kept = if key.1 {
            Rc::clone(&self.parts_ref().code_kept)
        } else {
            self.kept(&state)
        };
        let n = self.push(state, parent)?;
        let parts = self.parts();
        parts.by_save_point.push(key.1);
        parts.node_of.insert(key, n);
        parts.edges.push(Vec::new());
        parts.at.push(At::new(kept));
        self.queue.push_back(n);
        Some(n)
    }

    /// Explores from first play by components, until nothing is left to do or the
    /// bound is reached.
    pub(super) fn explore_components(&mut self, first: State) {
        let context = self.context(&first);
        let key = self.key(first, &context);
        let Some(n) = self.add_node(first, (key, false), Parent::Start) else {
            return;
        };
        for c in self.kept(&first).iter().copied() {
            let value = and(&first.registers.gprms, &self.parts_ref().bits[c]);
            let i = self.note_value(c, value, || None);
            self.reach(n, c, i);
        }
        while !self.bounded {
            if let Some(n) = self.queue.pop_front() {
                let state = self.nodes[n].state;
                for (button, key) in self.moves(&state) {
                    if self.bounded {
                        break;
                    }
                    self.expand((n, button, key), None);
                }
                continue;
            }
            let Some((c, at)) = self.parts().dirty.pop_front() else {
                break;
            };
            let parts = self.parts();
            if let Some(read) = parts.read_by.get_mut(&(c, at)) {
                read.queued = false;
            }
            let Some(slot) = parts.at[at.0].slot(c) else {
                continue;
            };
            // Each new value in turn; those met meanwhile too.
            while !self.bounded {
                let parts = self.parts();
                let reach = &parts.at[at.0].reach[slot];
                let count = reach.list.len() as u32;
                let Some(read) = parts.read_by.get_mut(&(c, at)) else {
                    break;
                };
                if read.next >= count {
                    break;
                }
                let k = read.next;
                read.next += 1;
                let value = reach.list[k as usize];
                if !self.read_alike(at, c, slot, k) {
                    self.expand(at, Some((c, value)));
                }
            }
        }
    }

    /// Whether the key press `at` was made for a value of component `c` (kept in slot
    /// `slot` of its node) alike in every bit of it that its runs read to the `k`th
    /// value that reaches its node: the press's runs with the new value would go as
    /// theirs do, and the flows of those runs pass it on. Every value before it was
    /// made or was alike to one made, as the values to make it for again are taken in
    /// order.
    fn read_alike(&mut self, at: Move, c: usize, slot: usize, k: u32) -> bool {
        let parts = self.parts();
        let list = &parts.at[at.0].reach[slot].list;
        let values = &parts.values[c].list;
        let Some(read) = parts.read_by.get_mut(&(c, at)) else {
            return false;
        };
        if read.taken != read.mask {
            // The bits read have grown: taken again.
            read.made_for.clear();
            read.upto = 0;
            read.taken = read.mask;
        }
        for &v in &list[read.upto as usize..k as usize] {
            read.made_for.insert(and(&values[v as usize], &read.mask));
        }
        read.upto = read.upto.max(k);
        !read
            .made_for
            .insert(and(&values[list[k as usize] as usize], &read.mask))
    }

    /// Makes the key press `at` with every value that reaches its node of the
    /// components its runs read (with component `pinned.0` given its `pinned.1`th
    /// value alone, if given), and follows the states it leads to.
    fn expand(&mut self, at: Move, pinned: Option<(usize, u32)>) {
        let (n, button, _) = at;
        let base = State {
            button,
            ..self.nodes[n].state
        };
        let from = Rc::clone(&self.parts_ref().at[n].kept);
        let assign: Vec<Given> = pinned
            .map(|(c, i)| {
                let parts = self.parts_ref();
                (c, parts.bits[c], parts.values[c].list[i as usize])
            })
            .into_iter()
            .collect();
        let mut budget = MOST_RUNS;
        let by_save_point = self.parts_ref().by_save_point[n];
        self.enumerate(at, base, &from, assign, None, &mut budget, by_save_point);
    }

    /// Runs the key press `at` from `base` with the components of `assign` given their
    /// values (or takes `run`, made so), then, for the first component whose bits it
    /// reads beyond those its value was chosen by, again with each value that reaches
    /// the node and differs in them; once every bit read is chosen, follows the state
    /// it leads to. With `by_save_point`, the press is made in or into the save code's
    /// screens explored by save point, and leads to them.
    #[allow(clippy::too_many_arguments, reason = "the parts of one press")]
    fn enumerate(
        &mut self,
        at: Move,
        base: State,
        from: &Kept,
        assign: Vec<Given>,
        run: Option<Run>,
        budget: &mut usize,
        by_save_point: bool,
    ) {
        if self.bounded {
            return;
        }
        let run = match run {
            Some(run) => run,
            None => {
                if *budget == 0 {
                    self.bounded = true;
                    return;
                }
                *budget -= 1;
                match self.run_given(base, at.2, &assign) {
                    Some(run) => run,
                    None => return,
                }
            }
        };
        let into_code = self.parts_ref().bounds.is_some() && is_code(self.scene_of(&run.next));
        if by_save_point {
            if !into_code {
                // A way out of the save code's screens explored by save point: it
                // leads where the same press leads from the screen of the same symbol
                // reached with the values first met (below), which every value
                // reaches.
                self.leave_code(at, from, &run);
                return;
            }
        } else if self.scene_of(&base).is_screen() && self.scene_of(&run.next).is_screen() {
            // Within the disc's own screens the values first met stand for the others,
            // as the save code's registers do: their menus are kept whole, and every
            // value is passed on, so that their ways out are made with every value.
            if !into_code || is_code(self.scene_of(&base)) {
                self.follow_run(at, from, run, false, false);
                return;
            }
            // Into the save code's screens: so, and they are explored by save point
            // too, with every value that reaches them, the press made again with each
            // that differs in the bits it reads.
            if assign.is_empty() {
                self.follow_run(at, from, run.clone(), false, false);
            }
            self.enumerate(at, base, from, assign, Some(run), budget, true);
            return;
        }
        let mut wanted = None;
        for &c in from.iter() {
            let read = and(&run.read, &self.parts_ref().bits[c]);
            if read == NO_BITS {
                continue;
            }
            let parts = self.parts();
            let node = &mut parts.at[at.0];
            let slot = node
                .slot(c)
                .expect("a node keeps the components it is pressed with");
            match parts.read_by.entry((c, at)) {
                Entry::Occupied(mut e) => {
                    let r = e.get_mut();
                    r.mask = or(&r.mask, &read);
                }
                Entry::Vacant(e) => {
                    // The values that reach the node so far are taken below.
                    e.insert(Read {
                        mask: read,
                        made_for: FastSet::default(),
                        taken: NO_BITS,
                        upto: 0,
                        next: node.reach[slot].list.len() as u32,
                        queued: false,
                    });
                    node.deps[slot].push(at);
                }
            }
            let given = assign.iter().find(|g| g.0 == c);
            let chosen = given.map_or(NO_BITS, |g| g.1);
            if wanted.is_none() && without(&read, &chosen) != NO_BITS {
                wanted = Some((c, slot, or(&read, &chosen), given.copied()));
            }
        }
        let Some((c, slot, mask, given)) = wanted else {
            self.follow_run(at, from, run, true, by_save_point);
            return;
        };
        // The values of the component that reach the node and differ in the bits
        // read, the run's own first, so that it is not made again.
        let own = and(&run.input.registers.gprms, &self.parts_ref().bits[c]);
        let mut choices = vec![own];
        let mut seen: FastSet<Bits> = [and(&own, &mask)].into_iter().collect();
        let parts = self.parts_ref();
        for &i in &parts.at[at.0].reach[slot].list {
            let v = &parts.values[c].list[i as usize];
            if let Some((_, m, value)) = given
                && and(v, &m) != and(&value, &m)
            {
                continue;
            }
            if seen.insert(and(v, &mask)) {
                choices.push(*v);
            }
        }
        let mut run = Some(run);
        for v in choices {
            let mut other: Vec<Given> = assign.iter().filter(|g| g.0 != c).copied().collect();
            other.push((c, mask, v));
            self.enumerate(at, base, from, other, run.take(), budget, by_save_point);
            if self.bounded {
                return;
            }
        }
    }

    /// Presses `key` in `base` with the components of `assign` given their values.
    fn run_given(&mut self, base: State, key: Key, assign: &[Given]) -> Option<Run> {
        let mut input = base;
        for &(c, _, value) in assign {
            let bits = self.parts_ref().bits[c];
            for g in 0..GPRMS as usize {
                let r = &mut input.registers.gprms[g];
                *r = (*r & !bits[g]) | value[g];
            }
        }
        // A decision that may depend on some bits or others depends, where it can, on
        // bits that tell nodes apart or whose values are already given: so it needs no
        // other value of a component.
        let mut provenance = Provenance::default();
        let all = self.parts_ref().all;
        provenance.prefer = std::array::from_fn(|g| !all[g]);
        for &(_, mask, _) in assign {
            provenance.prefer = or(&provenance.prefer, &mask);
        }
        let notes = &mut self.notes;
        let next = match self
            .vm
            .press_traced(input, key, &mut |x| notes.note(x), &mut provenance)
        {
            Ok(next) => next,
            Err(fault) => {
                self.notes.faults.push(fault);
                return None;
            }
        };
        let context = self.context(&input);
        let to = self.context(&next);
        let mut live: Bits = std::array::from_fn(|g| !to.dead[g]);
        for g in self.options.untracked.iter() {
            live[usize::from(g)] = 0;
        }
        let mut read = provenance.read;
        let mut dead_read = false;
        for g in 0..GPRMS as usize {
            let (kept, _) = provenance.kept(g);
            let made = provenance.dependent(g) & live[g] & !kept;
            if made != 0 {
                read = or(&read, &provenance.sources(g, made));
            }
            if kept & live[g] & context.dead[g] != 0 {
                dead_read = true;
            }
        }
        if and(&read, &context.dead) != NO_BITS {
            dead_read = true;
        }
        Some(Run {
            next,
            input,
            provenance,
            read,
            dead_read,
        })
    }

    /// Notes what `run` does to the components, and follows the state it leads to: the values of the node
    /// it was made in that hold the bits it read of a component as its own did (all of
    /// them, unless `guarded`) are passed on to the node it leads to, changed as it
    /// changed its own in place; a value it leaves in a component otherwise is given
    /// to that node alone. With `by_save_point`, the state it leads to is one of the
    /// save code's screens explored by save point.
    fn follow_run(&mut self, at: Move, from: &Kept, run: Run, guarded: bool, by_save_point: bool) {
        let (n, button, key) = at;
        let Run {
            next,
            input,
            provenance,
            read,
            dead_read,
        } = run;
        self.note_run(key, &input, &next, dead_read);
        let needs = self.needs(from, &input, &read);
        let made = Made {
            at,
            needs: Rc::clone(&needs),
            from: None,
        };
        let to = self.context(&next);
        let told = self.key(next, &to);
        let key_of = match &self.parts_ref().bounds {
            Some(bounds) if by_save_point => Self::by_save_point(bounds, told),
            _ => (told, false),
        };
        let target = match self.parts_ref().node_of.get(&key_of) {
            Some(&m) => m,
            None => {
                let parent = Parent::Press {
                    from: n,
                    button,
                    key,
                };
                let Some(m) = self.add_node(next, key_of, parent) else {
                    return;
                };
                m
            }
        };
        let after = Rc::clone(&self.parts_ref().at[target].kept);
        for &c in after.iter() {
            let bits = self.parts_ref().bits[c];
            let value = and(&next.registers.gprms, &bits);
            if from.contains(&c) {
                let mut keep = NO_BITS;
                let mut flip = NO_BITS;
                for g in 0..GPRMS as usize {
                    let (k, f) = provenance.kept(g);
                    keep[g] = k & bits[g];
                    flip[g] = f & bits[g];
                }
                if keep != NO_BITS {
                    // Kept, or changed in place: every value of the node that the
                    // run's own value stands for is passed on, changed the same way.
                    let (guard_mask, guard) = needs
                        .iter()
                        .find(|g| g.0 == c)
                        .filter(|_| guarded)
                        .map_or((NO_BITS, NO_BITS), |&(_, mask, value)| (mask, value));
                    let constant = without(&value, &keep);
                    let constant = without(&constant, &flip);
                    let transform = Transform {
                        guard_mask,
                        guard,
                        keep,
                        flip,
                        constant,
                    };
                    if keep != bits || flip != NO_BITS {
                        self.note_transform(c, transform, &made);
                    }
                    self.add_flow(n, c, transform, target, &made);
                    continue;
                }
            }
            let i = self.note_value(c, value, || Some(made.clone()));
            self.reach(target, c, i);
        }
        self.add_edge(n, button, key, needs, target);
    }

    /// What a run made in `input` that read `read` needed of the components `from`.
    fn needs(&self, from: &Kept, input: &State, read: &Bits) -> Needs {
        from.iter()
            .filter_map(|&c| {
                let bits = self.parts_ref().bits[c];
                let mask = and(read, &bits);
                (mask != NO_BITS).then(|| (c, mask, and(&input.registers.gprms, &mask)))
            })
            .collect()
    }

    /// Keeps the move of button `button` and key `key` from node `n` to node `target`,
    /// by a run that needed `needs`, for the witness search, unless it has enough.
    fn add_edge(&mut self, n: usize, button: u32, key: Key, needs: Needs, target: usize) {
        let parts = self.parts();
        let count = parts
            .known_edges
            .entry((n, button, key, target))
            .or_insert(0);
        if usize::from(*count) < MOST_NEEDS
            && !parts.edges[n]
                .iter()
                .any(|e| e.button == button && e.key == key && e.to == target && e.needs == needs)
        {
            *count += 1;
            parts.edges[n].push(Edge {
                button,
                key,
                needs,
                to: target,
            });
        }
    }

    /// Notes what a run of `key` from `input` to `next` tells of the menus: whether it
    /// read dead bits (as `dead_read` says), and whether it is a way out.
    fn note_run(&mut self, key: Key, input: &State, next: &State, dead_read: bool) {
        if dead_read {
            let scene = self.scene_of(input);
            self.notes.found.insert(Finding::DeadRead {
                menu: input.menu,
                scene,
            });
        }
        if matches!(key, Key::Enter | Key::Wait) && next.menu != input.menu {
            self.notes.way_out.insert(input.menu);
        }
    }

    /// Notes a run out of the save code's screens explored by save point, which is not
    /// followed. For the witness search, it is kept as a move to the node of the state
    /// it leads to, if there is one: play from another scene leads to that scene's.
    fn leave_code(&mut self, at: Move, from: &Kept, run: &Run) {
        let (n, button, key) = at;
        self.note_run(key, &run.input, &run.next, run.dead_read);
        let to = self.context(&run.next);
        let told = (self.key(run.next, &to), false);
        if let Some(&target) = self.parts_ref().node_of.get(&told) {
            let needs = self.needs(from, &run.input, &run.read);
            self.add_edge(n, button, key, needs, target);
        }
    }

    /// The index of `value` among the values component `c` takes anywhere, noted with
    /// how `made` says it was made if it is new.
    fn note_value(&mut self, c: usize, value: Bits, made: impl FnOnce() -> Option<Made>) -> u32 {
        let values = &mut self.parts().values[c];
        if let Some(&i) = values.index.get(&value) {
            return i;
        }
        let i = values.list.len() as u32;
        values.list.push(value);
        values.index.insert(value, i);
        values.made.push(made());
        i
    }

    /// Notes a change key presses make to component `c` in place, made as `made`
    /// says, for the witness search.
    fn note_transform(&mut self, c: usize, t: Transform, made: &Made) {
        let parts = self.parts();
        if parts.known_transforms.insert((c, t)) {
            parts.transforms[c].push((t, made.clone()));
        }
    }

    /// Notes that the values of component `c` at node `n` that `t` applies to reach
    /// node `to`, changed by `t`, by a run made as `made` says: those that reach `n`
    /// now and those that reach it later.
    fn add_flow(&mut self, n: usize, c: usize, t: Transform, to: usize, made: &Made) {
        let parts = self.parts();
        // Most runs of a press pass a component on as the runs before did: a flow
        // among the last few added from the node is known without looking it up.
        let node = &parts.at[n];
        if let Some(slot) = node.slot(c)
            && node.flows[slot]
                .iter()
                .rev()
                .take(RECENT_FLOWS)
                .any(|f| f.to == to as u32 && parts.flow_transforms[f.transform as usize] == t)
        {
            return;
        }
        let next = parts.flow_transforms.len() as u32;
        let id = *parts.transform_index.entry(t).or_insert(next);
        if id == next {
            parts.flow_transforms.push(t);
        }
        if !parts
            .known_flows
            .insert((n as u32, c as u32, id, to as u32))
        {
            return;
        }
        let bits = parts.bits[c];
        let changes = t.keep != bits || t.flip != NO_BITS || t.constant != NO_BITS;
        let made_index = if changes {
            parts.flow_made.push(made.clone());
            parts.flow_made.len() as u32 - 1
        } else {
            NONE
        };
        let node = &mut parts.at[n];
        let slot = node
            .slot(c)
            .expect("a node keeps the components it is pressed with");
        let flow = Flow {
            to: to as u32,
            transform: id,
            made: made_index,
        };
        node.flows[slot].push(flow);
        // The values that reach `n` now, in order: those met while they are passed on
        // reach it after the flow was added, which passes them on itself.
        let present = node.reach[slot].list.len();
        if !changes && t.guard_mask == NO_BITS {
            // Every value is passed on as it is: none is passed that is there already.
            let Some(to_slot) = parts.at[to].slot(c) else {
                return;
            };
            if parts.at[to].reach[to_slot].holds(&parts.at[n].reach[slot]) {
                return;
            }
            for k in 0..present {
                let parts = self.parts_ref();
                let i = parts.at[n].reach[slot].list[k];
                if !parts.at[to].reach[to_slot].contains(i) {
                    self.reach(to, c, i);
                }
            }
            return;
        }
        for k in 0..present {
            let i = self.parts_ref().at[n].reach[slot].list[k];
            self.pass(c, i, flow, &mut None);
        }
    }

    /// Passes the `i`th value of component `c` on by `flow`, if its transform applies:
    /// to `work` if given, else to the node it leads to at once.
    fn pass(&mut self, c: usize, i: u32, flow: Flow, work: &mut Option<&mut Vec<(usize, u32)>>) {
        let parts = self.parts_ref();
        let t = parts.flow_transforms[flow.transform as usize];
        let value = parts.values[c].list[i as usize];
        if !t.applies(&value) {
            return;
        }
        let v = t.apply(&value);
        let parts = self.parts_ref();
        let j = if v == value {
            i
        } else {
            match parts.values[c].index.get(&v) {
                Some(&j) => j,
                None => {
                    let made = Made {
                        from: Some(i),
                        ..parts.flow_made[flow.made as usize].clone()
                    };
                    self.note_value(c, v, || Some(made))
                }
            }
        };
        match work {
            Some(work) => work.push((flow.to as usize, j)),
            None => {
                let node = &self.parts_ref().at[flow.to as usize];
                if node
                    .slot(c)
                    .is_some_and(|slot| !node.reach[slot].contains(j))
                {
                    self.reach(flow.to as usize, c, j);
                }
            }
        }
    }

    /// Notes that the `i`th value of component `c` reaches node `n`: the flows from
    /// `n` pass it on, and the key presses from `n` whose runs read the component are
    /// made again with it.
    fn reach(&mut self, n: usize, c: usize, i: u32) {
        let mut work = std::mem::take(&mut self.parts().work);
        work.push((n, i));
        while let Some((n, i)) = work.pop() {
            let parts = self.parts();
            let node = &mut parts.at[n];
            let Some(slot) = node.slot(c) else {
                continue;
            };
            if !node.reach[slot].insert(i) {
                continue;
            }
            for &at in &node.deps[slot] {
                if let Some(read) = parts.read_by.get_mut(&(c, at))
                    && !read.queued
                {
                    read.queued = true;
                    parts.dirty.push_back((c, at));
                }
            }
            for k in 0..parts.at[n].flows[slot].len() {
                let flow = self.parts_ref().at[n].flows[slot][k];
                self.pass(c, i, flow, &mut Some(&mut work));
            }
        }
        self.parts().work = work;
    }

    /// Takes the moves and what each of `nodes` (the nodes explored) needed, for the
    /// paths.
    pub(super) fn take_graph(&mut self, nodes: &[super::Node]) -> Graph {
        let menus = nodes.iter().map(|n| n.state.menu).collect();
        let parts = self.parts();
        let kept = parts.at.iter().map(|a| Rc::clone(&a.kept)).collect();
        // What only the exploration needs is let go before the witness search.
        parts.at = Vec::new();
        parts.read_by.clear();
        parts.read_by.shrink_to_fit();
        parts.known_flows.clear();
        parts.known_flows.shrink_to_fit();
        parts.transform_index.clear();
        parts.flow_transforms = Vec::new();
        parts.flow_made = Vec::new();
        let made_from = parts
            .values
            .iter()
            .enumerate()
            .map(|(c, v)| MadeFrom::of(c, v))
            .collect();
        Graph {
            edges: std::mem::take(&mut parts.edges),
            node_of: std::mem::take(&mut parts.node_of),
            bounds: parts.bounds.clone(),
            by_save_point: std::mem::take(&mut parts.by_save_point),
            values: std::mem::take(&mut parts.values),
            transforms: std::mem::take(&mut parts.transforms),
            bits: parts.bits.clone(),
            menus,
            kept,
            made_from,
        }
    }
}

/// What the exploration by components found, for finding the paths.
pub(super) struct Graph {
    edges: Vec<Vec<Edge>>,
    node_of: FastMap<NodeKey, usize>,
    /// The bounds the save code's screens are explored by save point with, if they
    /// are.
    bounds: Option<Vec<u16>>,
    /// Whether each node is one of the save code's screens explored by save point.
    by_save_point: Vec<bool>,
    values: Vec<Values>,
    transforms: Vec<Vec<(Transform, Made)>>,
    bits: Vec<Bits>,
    /// The menu of each node.
    menus: Vec<MenuRef>,
    /// The components each node keeps.
    kept: Vec<Kept>,
    /// For each component, its values by what they were first made from.
    made_from: Vec<MadeFrom>,
}

/// The values of a component by what they were first made from: by changing another
/// value in place, by a press that needed some of its bits to hold some value, or by
/// a press that needed none.
#[derive(Default)]
struct MadeFrom {
    changed: BTreeMap<u32, Vec<u32>>,
    needing: BTreeMap<Bits, BTreeMap<Bits, Vec<u32>>>,
    any: Vec<u32>,
}

impl MadeFrom {
    fn of(c: usize, values: &Values) -> MadeFrom {
        let mut out = MadeFrom::default();
        for (v, made) in values.made.iter().enumerate() {
            let Some(made) = made else {
                continue;
            };
            let v = v as u32;
            match (made.from, made.needs.iter().find(|g| g.0 == c)) {
                (Some(w), _) => out.changed.entry(w).or_default().push(v),
                (None, Some(&(_, mask, needed))) => out
                    .needing
                    .entry(mask)
                    .or_default()
                    .entry(needed)
                    .or_default()
                    .push(v),
                (None, None) => out.any.push(v),
            }
        }
        out
    }
}

/// A path found to a menu: the keys, the state they lead to, and whether they were
/// played on the machine to the menu.
pub(super) type Found = (Vec<Key>, State, bool);

/// A key press the witness search makes, with what it needs: the node, the button,
/// the key and the needs.
type Step = (usize, u32, Key, Needs);

/// A way between values the witness search looks for: the component, the value it
/// is from, and the bits and value it leads to.
type ValueWay = (usize, Bits, Bits, Bits);

/// The most presses the witness search makes to give a component a value, finding
/// the way again after each.
const MOST_ROUTE_STEPS: usize = 64;

/// The most values of a component the witness search goes through to find the
/// presses that lead from one to another.
const MOST_ROUTED_VALUES: usize = 4096;

impl Graph {
    /// The fewest key presses that lead component `c` from value `from` to one whose
    /// bits `mask` are `value`: among those that first made each value of it, from
    /// the value they needed it to hold (or from any, if they needed none), and those
    /// that change it in place.
    fn value_route(
        &self,
        c: usize,
        from: Bits,
        (mask, value): (&Bits, &Bits),
        work: &Cell<usize>,
    ) -> Option<Vec<Step>> {
        let values = &self.values[c];
        let start = *values.index.get(&from)?;
        let mut back: FastMap<u32, (u32, Step)> = FastMap::default();
        let mut queue = VecDeque::from([start]);
        let mut seen: FastSet<u32> = [start].into_iter().collect();
        while let Some(u) = queue.pop_front() {
            let held = values.list[u as usize];
            if and(&held, mask) == *value {
                let mut steps = Vec::new();
                let mut v = u;
                while v != start {
                    let (w, step) = back[&v].clone();
                    steps.push(step);
                    v = w;
                }
                steps.reverse();
                return Some(steps);
            }
            if seen.len() > MOST_ROUTED_VALUES || !spend(work) {
                return None;
            }
            let mut next = |v: u32, made: &Made| {
                if seen.insert(v) {
                    let (p, button, key) = made.at;
                    back.insert(v, (u, (p, button, key, Rc::clone(&made.needs))));
                    queue.push_back(v);
                }
            };
            for (t, made) in &self.transforms[c] {
                if t.applies(&held)
                    && let Some(&v) = values.index.get(&t.apply(&held))
                {
                    next(v, made);
                }
            }
            let index = &self.made_from[c];
            let needing = index
                .needing
                .iter()
                .filter_map(|(m, by)| by.get(&and(&held, m)));
            let from_here = index
                .changed
                .get(&u)
                .into_iter()
                .chain(needing)
                .flatten()
                .chain(&index.any);
            for &v in from_here {
                if let Some(made) = &values.made[v as usize] {
                    next(v, made);
                }
            }
        }
        None
    }

    /// The keys of the way the exploration found to `node`: each step's key with the
    /// arrow keys that select its button. Played from first play, they need not show
    /// the node's menu, as each step may have been made with other values of the
    /// components.
    pub(super) fn steps(nodes: &[super::Node], vm: &Vm<'_>, mut node: usize) -> Vec<Key> {
        let mut steps = Vec::new();
        while let Parent::Press { from, button, key } = nodes[node].parent {
            steps.push((from, button, key));
            node = from;
        }
        steps.reverse();
        let mut keys = Vec::new();
        for (from, button, key) in steps {
            let state = nodes[from].state;
            if state.button != button {
                let menu = vm.disc().menu(state.menu).expect("reached menus exist");
                keys.extend(arrows(menu, state.button, button));
            }
            keys.push(key);
        }
        keys
    }
}

/// The most key presses the witness search makes to try one move whose needs play
/// does not hold.
const MOST_PRESSES: usize = 20_000;

/// The most key presses the witness search makes in all, for each node.
const PRESSES_PER_NODE: usize = 200;

/// How deep the witness search goes in getting a component to a value a press needs:
/// a value made by a press that needs another, and so on.
const MOST_DEPTH: usize = 4;

/// The most states the witness search tries in looking for one that holds some values
/// near the one play is in.
const MOST_SEARCHED: usize = 4096;

/// The most states the witness search tries in all in such looks, for each node.
const SEARCHED_PER_NODE: usize = 4096;

/// The most states the witness search tries in all in such looks, and the most key
/// presses it makes in all, whatever the number of nodes.
const MOST_SEARCHED_IN_ALL: usize = 4_000_000;
const MOST_PRESSES_IN_ALL: usize = 4_000_000;

/// The most moves into a node the witness search tries, whose needs play does not
/// hold.
const MOST_REPAIRS: usize = 8;

/// Play on the machine, as the witness search makes it.
#[derive(Clone)]
struct Play {
    state: State,
    keys: Vec<Key>,
}

/// The search for play on the machine that shows each menu the exploration by
/// components reached: a *witness*.
struct Witnesses<'g, 'a> {
    graph: &'g Graph,
    vm: &'g Vm<'a>,
    /// The key of a state, as the exploration tells states apart.
    key: &'g dyn Fn(State) -> State,
    /// The first play found to each node.
    found: Vec<Option<Rc<Play>>>,
    /// The nodes found whose moves are still to follow.
    queue: VecDeque<usize>,
    /// For each menu play showed, the first play that did.
    hits: BTreeMap<MenuRef, Rc<Play>>,
    /// For each node, the moves into it: the node each is from, and its index there.
    preds: Vec<Vec<(usize, usize)>>,
    /// The key presses made for the move being tried, and in all.
    presses: usize,
    total: usize,
    /// The states tried in looking for values near play, which may be at most
    /// `most_searched`.
    searched: usize,
    most_searched: usize,
    /// The steps left for looking for ways through the moves found and the values.
    work: Cell<usize>,
    /// Whether the save code's screens explored by save point are searched: only
    /// once every other node has been, so that they spend none of its budgets.
    save_points: bool,
    /// For looking for routes: the nodes seen, as those marked with `mark`, the move
    /// into each by which it was seen, and the queue.
    marks: Vec<u32>,
    mark: u32,
    back: Vec<(usize, usize)>,
    route_queue: VecDeque<usize>,
    /// The first press of the way between values of a component, by the component,
    /// the value it is from, and the bits and value it leads to, with the steps that
    /// looking for it took.
    value_steps: FastMap<ValueWay, (Option<Step>, usize)>,
}

/// The most steps the witness search takes in all in looking for ways through the
/// moves found and the values of components.
const MOST_WORK: usize = 200_000_000;

/// What the witness search's budgets in all (states searched, presses and steps) are
/// divided by for the save code's screens explored by save point: play is rarely
/// found for those it does not reach by the moves found, and looking costs as much
/// as for the game's.
const SAVE_POINT_SHARE: usize = 8;

/// Counts a step of the witness search's looking for ways; false once none is left.
fn spend(work: &Cell<usize>) -> bool {
    let left = work.get();
    work.set(left.saturating_sub(1));
    left > 0
}

impl Witnesses<'_, '_> {
    /// The node of a state play reached, if the exploration followed it (it always
    /// should, as the exploration stands for every state play reaches).
    /// On the save code's screens, the node of the screen reached with the values first
    /// met if it is that one, else the node explored by save point.
    fn node(&self, state: State) -> Option<usize> {
        let (node, by_save_point) = self.nodes(state);
        node.or(by_save_point.filter(|_| self.save_points))
    }

    /// Whether the search takes node `n` now.
    fn searched(&self, n: usize) -> bool {
        self.save_points || !self.graph.by_save_point[n]
    }

    /// The node of a state play reached, and on the save code's screens explored by
    /// save point, its node so explored.
    fn nodes(&self, state: State) -> (Option<usize>, Option<usize>) {
        let key = (self.key)(state);
        let node = self.graph.node_of.get(&(key, false)).copied();
        let by_save_point = self.graph.bounds.as_ref().and_then(|bounds| {
            let menu = self.vm.disc().menu(state.menu)?;
            is_code(menu.scene).then_some(())?;
            self.graph
                .node_of
                .get(&Explorer::by_save_point(bounds, key))
                .copied()
        });
        (node, by_save_point)
    }

    /// Whether play holds the values `needs` says in the components it names.
    fn meets(play: &Play, needs: &[Given]) -> bool {
        needs
            .iter()
            .all(|(_, mask, value)| and(&play.state.registers.gprms, mask) == *value)
    }

    /// Notes play that reached a state, for its node and menu.
    fn reached(&mut self, play: &Play) {
        let first_menu = !self.hits.contains_key(&play.state.menu);
        let (node, by_save_point) = self.nodes(play.state);
        let new = [node, by_save_point].map(|n| n.filter(|&n| self.found[n].is_none()));
        if !first_menu && new == [None, None] {
            return;
        }
        let play = Rc::new(play.clone());
        if first_menu {
            self.hits.insert(play.state.menu, Rc::clone(&play));
        }
        // A node explored by save point is noted found while it is not yet searched,
        // and its moves followed once it is.
        for n in new.into_iter().flatten() {
            self.found[n] = Some(Rc::clone(&play));
            if self.searched(n) {
                self.queue.push_back(n);
            }
        }
    }

    /// Selects `button` with the arrow keys and presses `key`.
    fn press(&mut self, play: &mut Play, button: u32, key: Key) -> bool {
        if self.presses >= MOST_PRESSES {
            return false;
        }
        if play.state.button != button {
            let Some(menu) = self.vm.disc().menu(play.state.menu) else {
                return false;
            };
            for arrow in arrows(menu, play.state.button, button) {
                match self.vm.press(play.state, arrow) {
                    Ok(next) => play.state = next,
                    Err(_) => return false,
                }
                play.keys.push(arrow);
                self.presses += 1;
            }
            if play.state.button != button {
                return false;
            }
        }
        match self.vm.press(play.state, key) {
            Ok(next) => play.state = next,
            Err(_) => return false,
        }
        play.keys.push(key);
        self.presses += 1;
        self.reached(play);
        true
    }

    /// Follows, from each node found, the moves whose needs its play holds.
    fn forward(&mut self) {
        while let Some(n) = self.queue.pop_front() {
            let play = Rc::clone(self.found[n].as_ref().expect("queued nodes are found"));
            for e in 0..self.graph.edges[n].len() {
                let edge = &self.graph.edges[n][e];
                if self.found[edge.to].is_some()
                    || !self.searched(edge.to)
                    || !Self::meets(&play, &edge.needs)
                {
                    continue;
                }
                let (button, key) = (edge.button, edge.key);
                let mut next = (*play).clone();
                self.presses = 0;
                self.press(&mut next, button, key);
                self.total += self.presses;
            }
        }
    }

    /// Follows the moves found, then takes the moves into the nodes searched not yet
    /// reached until none is left or the budgets for `count` nodes, and at most a
    /// `share`th of those in all, are spent.
    fn search_nodes(&mut self, nodes: &[super::Node], count: usize, share: usize) {
        self.total = 0;
        self.searched = 0;
        self.work.set(MOST_WORK / share);
        self.most_searched = SEARCHED_PER_NODE
            .saturating_mul(count)
            .min(MOST_SEARCHED_IN_ALL / share);
        self.forward();
        let budget = PRESSES_PER_NODE
            .saturating_mul(count)
            .min(MOST_PRESSES_IN_ALL / share);
        let mut tried = vec![false; nodes.len()];
        loop {
            // The nodes not reached that some move leads to from one reached, of menus
            // not shown first.
            let frontier: Vec<usize> = (0..nodes.len())
                .filter(|&n| {
                    !tried[n]
                        && self.searched(n)
                        && self.found[n].is_none()
                        && self.preds[n]
                            .iter()
                            .any(|&(p, _)| self.found[p].is_some() && self.searched(p))
                })
                .collect();
            if frontier.is_empty() || self.total >= budget {
                break;
            }
            // The nodes of menus not shown yet first, one for each menu; the others
            // only once none is left, for the ways on from them.
            let (unshown, rest): (Vec<usize>, Vec<usize>) = frontier
                .into_iter()
                .partition(|&n| !self.hits.contains_key(&nodes[n].state.menu));
            let ways_on = unshown.is_empty();
            for n in if ways_on { rest } else { unshown } {
                if self.total >= budget {
                    break;
                }
                tried[n] = true;
                if self.found[n].is_none()
                    && (ways_on || !self.hits.contains_key(&nodes[n].state.menu))
                {
                    self.repair(n);
                    self.forward();
                }
            }
        }
    }

    /// Tries the moves into node `target` from nodes found whose needs their play does
    /// not hold, making it hold them first.
    fn repair(&mut self, target: usize) {
        let moves: Vec<(usize, usize)> = self.preds[target]
            .iter()
            .copied()
            .filter(|&(p, _)| self.found[p].is_some() && self.searched(p))
            .take(MOST_REPAIRS)
            .collect();
        for (p, e) in moves {
            if self.found[target].is_some() {
                return;
            }
            let edge = self.graph.edges[p][e].clone();
            if self.graph.by_save_point[p] {
                self.press_on_code(p, &edge);
                continue;
            }
            let start = (**self.found[p].as_ref().expect("only moves from nodes found")).clone();
            self.presses = 0;
            let mut play = start.clone();
            if !(self.satisfy(&mut play, p, &edge.needs, MOST_DEPTH, true)
                && self.press(&mut play, edge.button, edge.key))
            {
                let mut play = start;
                if self.satisfy(&mut play, p, &edge.needs, MOST_DEPTH, false) {
                    self.press_alike(&mut play, p, edge.button, edge.key);
                }
            }
            self.total += self.presses;
        }
        // The needs the exploration kept for the moves may all be of values no play
        // gives together: play is then looked for near each node found before it.
        let menu = self.graph.menus[target];
        let preds: Vec<usize> = self.preds[target]
            .iter()
            .map(|&(p, _)| p)
            .filter(|&p| self.searched(p))
            .take(MOST_REPAIRS)
            .collect();
        for p in preds {
            if self.found[target].is_some() || self.hits.contains_key(&menu) {
                return;
            }
            let Some(found) = self.found[p].clone() else {
                continue;
            };
            let mut play = (*found).clone();
            let within: BTreeSet<usize> = self.graph.edges[p]
                .iter()
                .filter(|e| e.to == target)
                .flat_map(|e| e.needs.iter().map(|g| g.0))
                .collect();
            let within: Vec<usize> = within.into_iter().collect();
            self.search_for(&mut play, &within, &|_, state: &State| state.menu == menu);
        }
    }

    /// Makes the move `edge` from node `p`, one of the save code's screens explored by
    /// save point. As the screens change no state, its needs are made to hold where
    /// play entered them, by the moves found from a node found before them, and the
    /// presses from there to `p` made again (the screens of each symbol have the same
    /// buttons).
    fn press_on_code(&mut self, p: usize, edge: &Edge) {
        // The ways back from `p` through the screens to the nodes found that enter them.
        let mut back: BTreeMap<usize, (usize, u32, Key)> = BTreeMap::new();
        let mut queue = VecDeque::from([p]);
        let mut entries = Vec::new();
        while let Some(n) = queue.pop_front() {
            for &(q, e) in &self.preds[n] {
                if back.contains_key(&q) || q == p {
                    continue;
                }
                let move_ = &self.graph.edges[q][e];
                back.insert(q, (n, move_.button, move_.key));
                if self.graph.by_save_point[q] {
                    queue.push_back(q);
                } else if self.found[q].is_some() {
                    entries.push(q);
                }
            }
        }
        for z in entries.into_iter().take(MOST_REPAIRS) {
            if self.found[edge.to].is_some() {
                return;
            }
            let mut presses = Vec::new();
            let mut n = z;
            while n != p {
                let (next, button, key) = back[&n];
                presses.push((button, key));
                n = next;
            }
            presses.push((edge.button, edge.key));
            let mut play = (**self.found[z].as_ref().expect("entries are found")).clone();
            self.presses = 0;
            let _ = self.satisfy(&mut play, z, &edge.needs, MOST_DEPTH, true)
                && presses
                    .into_iter()
                    .all(|(button, key)| self.press(&mut play, button, key));
            self.total += self.presses;
        }
    }

    /// Makes play, in node `at`, hold the values `needs` says, coming back to `at`.
    ///
    /// Unless `stay` is set, play may end in another node: the values a node's state
    /// was explored with may be values play never holds there (a look of a scene the
    /// values rule out, say), and the press made there is then made where play holds
    /// them.
    fn satisfy(
        &mut self,
        play: &mut Play,
        at: usize,
        needs: &[Given],
        depth: usize,
        stay: bool,
    ) -> bool {
        for _ in 0..3 {
            if Self::meets(play, needs) {
                return true;
            }
            if depth == 0 {
                return false;
            }
            for &(c, mask, value) in needs {
                let here = if stay {
                    Some(at)
                } else {
                    self.node(play.state)
                };
                let Some(here) = here else {
                    return false;
                };
                if and(&play.state.registers.gprms, &mask) != value
                    && !self.achieve(play, here, c, mask, value, depth - 1, stay)
                {
                    return false;
                }
            }
        }
        Self::meets(play, needs)
    }

    /// Makes, in the node play is in, the press of button `button` and key `key` of
    /// node `from` (the button that comes from the same button of the scene), by a move
    /// found there whose needs play holds.
    fn press_alike(&mut self, play: &mut Play, from: usize, button: u32, key: Key) -> bool {
        let Some(here) = self.node(play.state) else {
            return false;
        };
        let disc = self.vm.disc();
        let source = |n: usize, number: u32| {
            disc.menu(self.graph.menus[n])
                .and_then(|m| m.button(number))
                .map(|b| b.source)
        };
        let wanted = source(from, button);
        let alike = self.graph.edges[here].iter().find(|e| {
            e.key == key
                && Self::meets(play, &e.needs)
                && (matches!(key, Key::Title | Key::Menu | Key::Return)
                    || (wanted.is_some() && source(here, e.button) == wanted))
        });
        match alike {
            Some(edge) => {
                let (button, key) = (edge.button, edge.key);
                self.press(play, button, key)
            }
            None => false,
        }
    }

    /// Makes play, in node `at`, hold `value` in the bits `mask` of component `c`,
    /// coming back to `at`: by the fewest presses that lead from the value play holds
    /// to one that does, among those that first made each value (a counter stepped
    /// from the value before, say) and those that change the component in place,
    /// each made with the other values it needed.
    #[allow(clippy::too_many_arguments, reason = "the parts of one need")]
    fn achieve(
        &mut self,
        play: &mut Play,
        at: usize,
        c: usize,
        mask: Bits,
        value: Bits,
        depth: usize,
        stay: bool,
    ) -> bool {
        let before = play.clone();
        let mut here = at;
        // A press whose value was first made from part of the component may give
        // another value from the rest of it: the way is found again after each.
        for _ in 0..MOST_ROUTE_STEPS {
            if and(&play.state.registers.gprms, &mask) == value {
                break;
            }
            let current = and(&play.state.registers.gprms, &self.graph.bits[c]);
            let Some(step) = self.value_step(c, current, mask, value) else {
                break;
            };
            let (p, button, key, needs) = step;
            let before_step = play.clone();
            let mut done = self.go(play, here, p, depth)
                && self.satisfy(play, p, &needs, depth, true)
                && self.press(play, button, key);
            if !done {
                *play = before_step;
                done = self.satisfy(play, here, &needs, depth, false)
                    && self.press_alike(play, p, button, key);
            }
            match self.node(play.state).filter(|_| done) {
                Some(q) => here = q,
                None => break,
            }
        }
        if and(&play.state.registers.gprms, &mask) == value
            && (!stay || self.go(play, here, at, depth))
            && and(&play.state.registers.gprms, &mask) == value
        {
            return true;
        }
        *play = before;
        self.search(play, stay.then_some(at), c, &mask, &value)
    }

    /// The first of the fewest key presses that lead component `c` from value `from`
    /// to one whose bits `mask` are `value` ([`Graph::value_route`]), spending as many
    /// steps as looking for them does. The way between two values is the same each
    /// time it is looked for, and so is the number of steps it takes: it is looked for
    /// once, and the steps spent again each time, as if looked for again.
    fn value_step(&mut self, c: usize, from: Bits, mask: Bits, value: Bits) -> Option<Step> {
        let (step, spent) = match self.value_steps.get(&(c, from, mask, value)) {
            Some(known) => known.clone(),
            None => {
                let work = Cell::new(usize::MAX);
                let step = self
                    .graph
                    .value_route(c, from, (&mask, &value), &work)
                    .and_then(|steps| steps.into_iter().next());
                let known = (step, usize::MAX - work.get());
                self.value_steps
                    .insert((c, from, mask, value), known.clone());
                known
            }
        };
        // Looked for with the steps left, it would have found the way only if they
        // were enough, and spent them all otherwise.
        let left = self.work.get();
        if left >= spent {
            self.work.set(left - spent);
            step
        } else {
            self.work.set(0);
            None
        }
    }

    /// Makes play hold `value` in the bits `mask`, in node `at` if given, by the
    /// fewest moves found that lead there on the machine, trying at most
    /// [`MOST_SEARCHED`] states: for a puzzle whose parts play sets together, say.
    fn search(
        &mut self,
        play: &mut Play,
        at: Option<usize>,
        c: usize,
        mask: &Bits,
        value: &Bits,
    ) -> bool {
        self.search_for(play, &[c], &|w: &Self, state: &State| {
            and(&state.registers.gprms, mask) == *value
                && at.is_none_or(|n| w.node(*state) == Some(n))
        })
    }

    /// Takes play to a state `done` holds for, by the fewest moves found that lead
    /// there on the machine through nodes that keep the components `within` (where
    /// their values are kept: a panel's, say), trying at most [`MOST_SEARCHED`]
    /// states.
    fn search_for(
        &mut self,
        play: &mut Play,
        within: &[usize],
        done: &dyn Fn(&Self, &State) -> bool,
    ) -> bool {
        let mut states: Vec<(State, usize, Vec<Key>)> = vec![(play.state, usize::MAX, Vec::new())];
        let mut seen: FastSet<State> = [play.state].into_iter().collect();
        let mut i = 0;
        while i < states.len() && states.len() < MOST_SEARCHED {
            if self.searched >= self.most_searched {
                return false;
            }
            self.searched += 1;
            let state = states[i].0;
            if done(self, &state) {
                // The keys back to play's own state.
                let mut keys = Vec::new();
                let mut j = i;
                while j != 0 {
                    keys.extend(states[j].2.iter().rev());
                    j = states[j].1;
                }
                keys.reverse();
                for key in keys {
                    let Ok(next) = self.vm.press(play.state, key) else {
                        return false;
                    };
                    play.state = next;
                    play.keys.push(key);
                    self.presses += 1;
                    self.reached(play);
                }
                return true;
            }
            let Some(n) = self
                .node(state)
                .filter(|&n| within.iter().all(|c| self.graph.kept[n].contains(c)))
            else {
                i += 1;
                continue;
            };
            let moves: BTreeSet<(u32, Key)> = self.graph.edges[n]
                .iter()
                .map(|e| (e.button, e.key))
                .collect();
            for (button, key) in moves {
                let Some(menu) = self.vm.disc().menu(state.menu) else {
                    continue;
                };
                let mut keys = if state.button == button {
                    Vec::new()
                } else {
                    arrows(menu, state.button, button)
                };
                keys.push(key);
                let mut next = state;
                if keys.iter().any(|&k| match self.vm.press(next, k) {
                    Ok(s) => {
                        next = s;
                        false
                    }
                    Err(_) => true,
                }) {
                    continue;
                }
                if seen.insert(next) {
                    states.push((next, i, keys));
                }
            }
            i += 1;
        }
        false
    }

    /// Takes play from node `from` to node `to` by the moves the exploration found,
    /// making each move's needs hold on the way.
    fn go(&mut self, play: &mut Play, mut from: usize, to: usize, depth: usize) -> bool {
        // The moves that led elsewhere, left out of the ways found again.
        let mut failed: BTreeSet<(usize, u32, Key, usize)> = BTreeSet::new();
        for _ in 0..8 {
            if from == to {
                return true;
            }
            let Some(route) = self
                .route(play, from, to, true, &failed)
                .or_else(|| self.route(play, from, to, false, &failed))
            else {
                return false;
            };
            for edge in route {
                if !Self::meets(play, &edge.needs)
                    && depth > 0
                    && !self.satisfy(play, from, &edge.needs, depth - 1, true)
                {
                    return false;
                }
                if !self.press(play, edge.button, edge.key) {
                    return false;
                }
                match self.node(play.state) {
                    Some(n) if n == edge.to => from = n,
                    // Elsewhere than the move led: the way is found again from there.
                    Some(n) => {
                        failed.insert((from, edge.button, edge.key, edge.to));
                        from = n;
                        break;
                    }
                    None => return false,
                }
            }
        }
        from == to
    }

    /// The fewest moves from node `from` to node `to`, but for those of `failed`, only
    /// by moves whose needs play holds if `met` is set.
    fn route(
        &mut self,
        play: &Play,
        from: usize,
        to: usize,
        met: bool,
        failed: &BTreeSet<(usize, u32, Key, usize)>,
    ) -> Option<Vec<Edge>> {
        let graph = self.graph;
        // The nodes seen are those marked with this round's mark.
        self.mark = self.mark.wrapping_add(1);
        if self.mark == 0 {
            self.marks.fill(0);
            self.mark = 1;
        }
        let mark = self.mark;
        let mut queue = std::mem::take(&mut self.route_queue);
        queue.clear();
        queue.push_back(from);
        self.marks[from] = mark;
        let mut found = false;
        while let Some(n) = queue.pop_front() {
            if !spend(&self.work) {
                break;
            }
            if n == to {
                found = true;
                break;
            }
            for (e, edge) in graph.edges[n].iter().enumerate() {
                if (met && !Self::meets(play, &edge.needs))
                    || !self.searched(edge.to)
                    || failed.contains(&(n, edge.button, edge.key, edge.to))
                {
                    continue;
                }
                if self.marks[edge.to] != mark {
                    self.marks[edge.to] = mark;
                    self.back[edge.to] = (n, e);
                    queue.push_back(edge.to);
                }
            }
        }
        self.route_queue = queue;
        if !found {
            return None;
        }
        let mut route = Vec::new();
        let mut m = to;
        while m != from {
            let (p, e) = self.back[m];
            route.push(graph.edges[p][e].clone());
            m = p;
        }
        route.reverse();
        Some(route)
    }
}

/// The paths found to each menu shown: for each, play on the machine that shows it,
/// found by the witness search, or if none was found, the keys of the way the
/// exploration found, which need not show it.
///
/// The witness search plays on the machine from first play, following from each node
/// the moves the exploration found whose needs (the values of the components their
/// run read) the play to the node holds: those lead where the exploration found. Then,
/// for the nodes not yet reached, it takes the moves into them from a node reached
/// whose needs that play does not hold: where play holds other values, it goes first
/// to the press that first made a value that does, by the moves found, makes that
/// press (with the values it needed in turn), and comes back; and follows again.
pub(super) fn paths(
    nodes: &[super::Node],
    shown: &BTreeMap<MenuRef, usize>,
    vm: &Vm<'_>,
    graph: &Graph,
    key: &dyn Fn(State) -> State,
) -> BTreeMap<MenuRef, Found> {
    let mut preds = vec![Vec::new(); nodes.len()];
    for (n, edges) in graph.edges.iter().enumerate() {
        for (e, edge) in edges.iter().enumerate() {
            preds[edge.to].push((n, e));
        }
    }
    let mut search = Witnesses {
        graph,
        vm,
        key,
        found: vec![None; nodes.len()],
        queue: VecDeque::new(),
        hits: BTreeMap::new(),
        preds,
        presses: 0,
        total: 0,
        searched: 0,
        work: Cell::new(0),
        most_searched: 0,
        save_points: false,
        marks: vec![0; nodes.len()],
        mark: 0,
        back: vec![(0, 0); nodes.len()],
        route_queue: VecDeque::new(),
        value_steps: FastMap::default(),
    };
    if let Ok(start) = vm.start() {
        search.reached(&Play {
            state: start,
            keys: Vec::new(),
        });
    }
    // The save code's screens explored by save point are searched last, with budgets
    // of their own (a share of the others): from them, the search would follow ways
    // out that play rarely takes and spend on them the budgets the game's menus need.
    let by_save_point = |n: &usize| graph.by_save_point[*n];
    let saved = (0..nodes.len()).filter(by_save_point).count();
    search.search_nodes(nodes, nodes.len() - saved, 1);
    if saved > 0 {
        search.save_points = true;
        search.queue = (0..nodes.len())
            .filter(by_save_point)
            .filter(|&n| search.found[n].is_some())
            .collect();
        search.search_nodes(nodes, saved, SAVE_POINT_SHARE);
    }
    shown
        .iter()
        .map(|(&menu, &first)| match search.hits.get(&menu) {
            Some(play) => (menu, (play.keys.clone(), play.state, true)),
            None => {
                let keys = Graph::steps(nodes, vm, first);
                (menu, (keys, nodes[first].state, false))
            }
        })
        .collect()
}
