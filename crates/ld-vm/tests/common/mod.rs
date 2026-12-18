//! Play by goals instead of keys: find the keys that use a hotspot of the scene shown,
//! or walk to a scene without changing state, so that tests on lowered stacks name what
//! they do rather than where each button happens to sit.

// Each test file uses its own part of the helpers.
#![allow(dead_code)]

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ld_compile::enter_code::{OK, symbol_button};
use ld_compile::remote::{ENTER_CODE, GET_SAVE_CODE};
use ld_compile::savecode::SaveCodes;
use ld_compile::show_code::{NEXT, symbol_screen};
use ld_compile::{AdjacencyOverrides, Allocation, CompiledDisc, Limits, SKIP, allocate, compile};
use ld_ir::{Button, ButtonId, Disc, Life, MediaRef, Scene, SceneId, VariableId, VideoStandard};
use ld_myst::{BUTTON_ID_STEP, original_scene};
use ld_vm::{Key, State, Vm};

/// Whether `button` is one of the card's hotspot `index` that changes state or moves.
fn does_something(button: &Button, index: u32) -> bool {
    button.id.0 % BUTTON_ID_STEP == index
        && (!button.action.effects.is_empty() || button.action.go_to.is_some())
}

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
        Self::for_standard(disc, limits, VideoStandard::Pal)
    }

    /// Compiles `disc` under `limits` for `standard` and starts it.
    pub fn for_standard(disc: Disc, limits: &Limits, standard: VideoStandard) -> Self {
        let program = compile(&disc, &AdjacencyOverrides::default(), standard, limits)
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

    /// The scene of `state`, or for a hidden copy of a scene, the scene it is a copy
    /// of.
    pub fn scene_in(&self, state: &State) -> SceneId {
        original_scene(self.program.menu(state.menu).unwrap().scene)
    }

    /// The scene `scene` and its hidden copies, if it was split.
    pub fn copies_of(&self, scene: SceneId) -> Vec<&Scene> {
        self.disc
            .scenes
            .iter()
            .filter(|s| original_scene(s.id) == scene)
            .collect()
    }

    /// The stills that `scene` and its hidden copies can show.
    pub fn stills_of(&self, scene: SceneId) -> BTreeSet<MediaRef> {
        self.copies_of(scene)
            .iter()
            .flat_map(|s| std::iter::once(s.still).chain(s.variants.iter().map(|v| v.still)))
            .collect()
    }

    /// The value of a variable now.
    pub fn value(&self, variable: u32) -> u16 {
        self.value_in(&self.state, variable)
    }

    /// Presses `key`.
    pub fn press_key(&mut self, key: Key) {
        self.press(vec![key]);
    }

    /// Whether the menu shown plays a chain of clips.
    pub fn plays_clips(&self) -> bool {
        self.program.menu(self.state.menu).unwrap().plays_clips()
    }

    /// The clips of the menu shown play to their end. Where the chain can be skipped,
    /// skipping it first lands where its end does.
    pub fn wait(&mut self) {
        let menu = self.program.menu(self.state.menu).unwrap();
        if menu
            .button(self.state.button)
            .is_some_and(|b| b.source == SKIP)
        {
            let vm = self.vm();
            assert_eq!(
                vm.press(self.state, Key::Enter).unwrap(),
                vm.press(self.state, Key::Wait).unwrap(),
                "skipping the clips of {} lands elsewhere than their end",
                self.scene()
            );
        }
        self.press_key(Key::Wait);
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
        if source == SKIP {
            return true;
        }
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
        self.press_through(keys);
        true
    }

    /// Presses `keys`, the last of them Enter on a button, then waits for the button's
    /// own clips (a transition, such as a link's), which play in its scene before its
    /// move; the clips of the scene it leads to are left to play.
    fn press_through(&mut self, keys: Vec<Key>) {
        let here = self.scene();
        self.press(keys);
        while self.plays_clips() && self.scene() == here {
            self.wait();
        }
    }

    /// Whether the scene shown has a button that the card's hotspot `index` gives.
    pub fn shows(&self, index: u32) -> bool {
        self.select(self.state, |s| self.hotspot(s) == index)
            .is_some()
    }

    /// Whether the scene shown has a button of the card's hotspot `index` that does
    /// something: changes state or moves. One that only plays clips, a click's sounds,
    /// does not.
    pub fn works(&self, index: u32) -> bool {
        self.shows_where(|b| does_something(b, index))
    }

    /// As [`try_use`](Self::try_use), but only on a button that does something.
    pub fn try_work(&mut self, index: u32) -> bool {
        self.try_use_where(|b| does_something(b, index))
    }

    /// Whether the scene shown has a button for which `wanted` holds.
    pub fn shows_where(&self, wanted: impl Fn(&Button) -> bool) -> bool {
        self.select(self.state, |s| {
            let menu = self.program.menu(s.menu).unwrap();
            let source = menu.button(s.button).unwrap().source;
            let scene = self.disc.scene(menu.scene).unwrap();
            scene.buttons.iter().any(|b| b.id == source && wanted(b))
        })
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
        self.press_through(keys);
        true
    }

    /// Selects the button of the menu shown that came from `source`, on the disc's own
    /// screens (the pause menu, the save code, the keypad) as on a scene's, and presses
    /// Enter.
    pub fn use_source(&mut self, source: ButtonId) {
        let found = self.select(self.state, |s| {
            let menu = self.program.menu(s.menu).unwrap();
            menu.button(s.button).unwrap().source == source
        });
        let (mut keys, _) =
            found.unwrap_or_else(|| panic!("{}: no button from {source}", self.scene()));
        keys.push(Key::Enter);
        self.press(keys);
    }

    /// The symbols of the save code the pause menu shows now, read from its screens;
    /// play is left on the last.
    pub fn read_save_code(&mut self, codes: &SaveCodes) -> Vec<u8> {
        let length = codes.len();
        let screens: BTreeMap<MediaRef, u8> = (0..length)
            .flat_map(|p| (0..32).map(move |v| (symbol_screen(p, length, v).still(), v)))
            .collect();
        self.press_key(Key::Menu);
        self.use_source(GET_SAVE_CODE);
        let mut code = Vec::new();
        for position in 0..length {
            let still = self.program.menu(self.state.menu).unwrap().still.unwrap();
            code.push(screens[&still]);
            if position + 1 < length {
                self.use_source(NEXT);
            }
        }
        code
    }

    /// Types `code` on the keypad of the title menu's *Enter code*, from wherever play
    /// is, and presses *OK*.
    pub fn enter_save_code(&mut self, code: &[u8]) {
        self.press_key(Key::Title);
        self.use_source(ENTER_CODE);
        for &symbol in code {
            self.use_source(symbol_button(symbol));
        }
        self.use_source(OK);
    }

    /// The values of the progress variables now.
    pub fn progress(&self) -> BTreeMap<VariableId, u16> {
        self.disc
            .variables
            .iter()
            .filter(|v| v.life == Life::Progress)
            .map(|v| (v.id, self.value(v.id.0)))
            .collect()
    }

    /// Shows the save code from the pause menu, restarts from the title menu and types
    /// it in: play goes on from the checkpoint the code names, the arrival of the age
    /// play is in, with the progress as it was. Returns the checkpoint.
    pub fn save_code_round_trip(&mut self) -> SceneId {
        let codes = SaveCodes::new(&self.disc)
            .unwrap()
            .expect("the disc has save codes");
        let checkpoints = self.disc.checkpoints.as_ref().unwrap();
        let checkpoint = checkpoints.named_in(self.scene());
        let progress = self.progress();
        let code = self.read_save_code(&codes);
        self.enter_save_code(&code);
        assert_eq!(
            self.scene(),
            checkpoint,
            "the code {code:?} loads its checkpoint"
        );
        assert_eq!(
            self.progress(),
            progress,
            "the code {code:?} keeps the progress"
        );
        checkpoint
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
            if source == SKIP {
                return false;
            }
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
            let menu = self.program.menu(state.menu).unwrap();
            if self.scene_in(&state) == scene && !menu.plays_clips() {
                found = Some(state);
                break;
            }
            for key in Key::ARROWS.into_iter().chain([Key::Enter, Key::Wait]) {
                if key == Key::Enter
                    && (menu.buttons.is_empty()
                        || (!rides && !self.changes_nothing(&state))
                        || touches(&state))
                {
                    continue;
                }
                // A button's own clips, such as a click's sound, play through in its
                // scene before the next key, as `press_through` lets them.
                let mut next = vm.press(state, key).unwrap();
                let mut keys = vec![key];
                if key == Key::Enter {
                    let here = self.scene_in(&state);
                    while self.program.menu(next.menu).unwrap().plays_clips()
                        && self.scene_in(&next) == here
                    {
                        next = vm.press(next, Key::Wait).unwrap();
                        keys.push(Key::Wait);
                    }
                }
                if let Entry::Vacant(e) = seen.entry(next) {
                    e.insert(Some((state, keys)));
                    queue.push_back(next);
                }
            }
        }
        let Some(mut at) = found else {
            return false;
        };
        let mut keys = Vec::new();
        while let Some((before, more)) = &seen[&at] {
            keys.extend(more.iter().rev());
            at = *before;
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
        let script = self.script();
        assert_eq!(self.vm().run(&script).unwrap().last().state, self.state);
        script
    }

    /// The keys pressed so far, as a script.
    pub fn script(&self) -> String {
        let script: Vec<&str> = self.keys.iter().map(|k| k.name()).collect();
        script.join(" ")
    }
}

/// Plays `script` from first play on `disc` compiled under `limits` for `standard`,
/// and returns the scene it ends on and the values of `variables` there.
pub fn play_script(
    disc: &Disc,
    limits: &Limits,
    standard: VideoStandard,
    script: &str,
    variables: &[VariableId],
) -> (SceneId, Vec<u16>) {
    let program = compile(disc, &AdjacencyOverrides::default(), standard, limits)
        .unwrap_or_else(|e| panic!("{e}"));
    let allocation = allocate(disc, limits).unwrap();
    let last = *Vm::new(&program).run(script).unwrap().last();
    let values = variables
        .iter()
        .map(|v| allocation.fields[v].value(&last.state.registers.gprms))
        .collect();
    (last.scene, values)
}
