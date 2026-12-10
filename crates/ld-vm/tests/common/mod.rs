//! Play by goals instead of keys: find the keys that use a hotspot of the scene shown,
//! or walk to a scene without changing state, so that tests on lowered stacks name what
//! they do rather than where each button happens to sit.

// Each test file uses its own part of the helpers.
#![allow(dead_code)]

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ld_compile::{AdjacencyOverrides, Allocation, CompiledDisc, Limits, allocate, compile};
use ld_ir::{Button, Disc, Life, SceneId, VariableId, VideoStandard};
use ld_myst::BUTTON_ID_STEP;
use ld_vm::{Key, State, Vm};

/// A lowered stack, compiled, with the keys played so far.
pub struct Player {
    pub disc: Disc,
    pub program: CompiledDisc,
    pub allocation: Allocation,
    /// The keys pressed since first play.
    pub keys: Vec<Key>,
    /// Where they lead.
    pub state: State,
}

impl Player {
    /// Compiles `disc` under `limits` and starts it.
    pub fn new(disc: Disc, limits: &Limits) -> Self {
        let program = compile(
            &disc,
            &AdjacencyOverrides::default(),
            VideoStandard::Pal,
            limits,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let allocation = allocate(&disc, limits).unwrap();
        let state = Vm::new(&program).start().unwrap();
        Self {
            disc,
            program,
            allocation,
            keys: Vec::new(),
            state,
        }
    }

    pub fn vm(&self) -> Vm<'_> {
        Vm::new(&self.program)
    }

    /// The scene shown.
    pub fn scene(&self) -> SceneId {
        self.scene_in(&self.state)
    }

    /// The scene of `state`.
    pub fn scene_in(&self, state: &State) -> SceneId {
        self.program.menu(state.menu).unwrap().scene
    }

    /// The value of a variable now.
    pub fn value(&self, variable: u32) -> u16 {
        self.value_in(&self.state, variable)
    }

    /// Presses `keys` in turn.
    fn press(&mut self, keys: Vec<Key>) {
        let vm = Vm::new(&self.program);
        let mut state = self.state;
        for &key in &keys {
            state = vm.press(state, key).unwrap();
        }
        self.state = state;
        self.keys.extend(keys);
    }

    /// The arrow keys that select a button of the menu shown for which `wanted` holds,
    /// and the state they leave, if the menu shows one.
    fn select(&self, from: State, wanted: impl Fn(&State) -> bool) -> Option<(Vec<Key>, State)> {
        let vm = self.vm();
        let mut seen = BTreeMap::from([(from, Vec::new())]);
        let mut queue = VecDeque::from([from]);
        while let Some(state) = queue.pop_front() {
            let keys = seen[&state].clone();
            if wanted(&state) {
                return Some((keys, state));
            }
            for key in Key::ARROWS {
                let next = vm.press(state, key).unwrap();
                if let Entry::Vacant(e) = seen.entry(next) {
                    let mut more = keys.clone();
                    more.push(key);
                    e.insert(more);
                    queue.push_back(next);
                }
            }
        }
        None
    }

    /// The hotspot of the IR button selected in `state`.
    fn hotspot(&self, state: &State) -> u32 {
        let menu = self.program.menu(state.menu).unwrap();
        menu.button(state.button).unwrap().source.0 % BUTTON_ID_STEP
    }

    /// Whether the button selected in `state` changes no variable but those of a
    /// scene's own, which leaving it forgets.
    fn changes_nothing(&self, state: &State) -> bool {
        let menu = self.program.menu(state.menu).unwrap();
        let source = menu.button(state.button).unwrap().source;
        let scene = self.disc.scene(menu.scene).unwrap();
        let button = scene.buttons.iter().find(|b| b.id == source).unwrap();
        button.action.effects.iter().all(|e| {
            let variable = self.disc.variable(e.variable()).unwrap();
            matches!(variable.life, Life::Local(_))
        })
    }

    /// Selects a button of the scene shown that the card's hotspot `index` gives, and
    /// presses Enter; `false`, with nothing pressed, if the scene shows none.
    pub fn try_use(&mut self, index: u32) -> bool {
        let Some((mut keys, _)) = self.select(self.state, |s| self.hotspot(s) == index) else {
            return false;
        };
        keys.push(Key::Enter);
        self.press(keys);
        true
    }

    /// Whether the scene shown has a button that the card's hotspot `index` gives.
    pub fn shows(&self, index: u32) -> bool {
        self.select(self.state, |s| self.hotspot(s) == index)
            .is_some()
    }

    /// Selects a button of the scene shown for which `wanted` holds, and presses Enter;
    /// `false`, with nothing pressed, if the scene shows none.
    pub fn try_use_where(&mut self, wanted: impl Fn(&Button) -> bool) -> bool {
        let found = self.select(self.state, |s| {
            let menu = self.program.menu(s.menu).unwrap();
            let source = menu.button(s.button).unwrap().source;
            let scene = self.disc.scene(menu.scene).unwrap();
            scene.buttons.iter().any(|b| b.id == source && wanted(b))
        });
        let Some((mut keys, _)) = found else {
            return false;
        };
        keys.push(Key::Enter);
        self.press(keys);
        true
    }

    /// As [`try_use`](Self::try_use), but the scene must show it.
    pub fn use_hotspot(&mut self, index: u32) {
        assert!(
            self.try_use(index),
            "{}: no button of hotspot {index}",
            self.scene()
        );
    }

    /// Walks to `scene` by the fewest keys, pressing Enter only on buttons that change
    /// no variable but a scene's own.
    pub fn walk_to(&mut self, scene: SceneId) {
        assert!(
            self.try_walk_keeping(scene, &[]),
            "{} cannot walk to {scene}",
            self.scene()
        );
    }

    /// As [`walk_to`](Self::walk_to), but never pressing a button that changes one of
    /// `keep`; `false`, with nothing pressed, if there is no such way.
    pub fn try_walk_keeping(&mut self, scene: SceneId, keep: &[u32]) -> bool {
        self.find_way(scene, keep, false)
    }

    /// As [`try_walk_keeping`](Self::try_walk_keeping), but pressing Enter also on
    /// buttons that change other variables than a scene's own, such as an elevator's
    /// floor on the way, as long as they change none of `keep`.
    pub fn try_ride_keeping(&mut self, scene: SceneId, keep: &[u32]) -> bool {
        self.find_way(scene, keep, true)
    }

    /// Goes to `scene` by the fewest keys, never pressing a button that changes one of
    /// `keep`, nor, unless `rides`, one that changes more than a scene's own variables.
    fn find_way(&mut self, scene: SceneId, keep: &[u32], rides: bool) -> bool {
        let vm = self.vm();
        let touches = |state: &State| {
            let menu = self.program.menu(state.menu).unwrap();
            let source = menu.button(state.button).unwrap().source;
            let scene = self.disc.scene(menu.scene).unwrap();
            let button = scene.buttons.iter().find(|b| b.id == source).unwrap();
            button
                .action
                .effects
                .iter()
                .any(|e| keep.contains(&e.variable().0))
        };
        let mut seen = BTreeMap::from([(self.state, None)]);
        let mut queue = VecDeque::from([self.state]);
        let mut found = None;
        while let Some(state) = queue.pop_front() {
            if self.scene_in(&state) == scene {
                found = Some(state);
                break;
            }
            for key in Key::ARROWS.into_iter().chain([Key::Enter]) {
                if key == Key::Enter
                    && ((!rides && !self.changes_nothing(&state)) || touches(&state))
                {
                    continue;
                }
                let next = vm.press(state, key).unwrap();
                if let Entry::Vacant(e) = seen.entry(next) {
                    e.insert(Some((state, key)));
                    queue.push_back(next);
                }
            }
        }
        let Some(mut at) = found else {
            return false;
        };
        let mut keys = Vec::new();
        while let Some((before, key)) = seen[&at] {
            keys.push(key);
            at = before;
        }
        keys.reverse();
        self.press(keys);
        true
    }

    /// Every state the machine reaches from first play.
    pub fn every_state(&self) -> BTreeSet<State> {
        let vm = self.vm();
        let start = vm.start().unwrap();
        let mut seen = BTreeSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(state) = queue.pop_front() {
            for key in Key::ALL {
                let next = vm.press(state, key).unwrap();
                if seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        seen
    }

    /// The value of a variable in `state`.
    pub fn value_in(&self, state: &State, variable: u32) -> u16 {
        self.allocation.fields[&VariableId(variable)].value(&state.registers.gprms)
    }

    /// Checks that the keys pressed so far, replayed as a script from first play, end
    /// where play is, and returns the script.
    pub fn replays(&self) -> String {
        let script: Vec<&str> = self.keys.iter().map(|k| k.name()).collect();
        let script = script.join(" ");
        assert_eq!(self.vm().run(&script).unwrap().last().state, self.state);
        script
    }
}
