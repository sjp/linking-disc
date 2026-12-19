//! The menus of one scene: one per still and set of shown buttons the scene can have,
//! and the chains of commands that pick among them.
//!
//! Before the scenes are placed in titlesets, jumps are written with provisional
//! targets: [`LOCAL`] for the scene's own menus (`menu` counted from 1 in the scene's
//! list) and [`ENTER`] for the entry of another scene (`menu` its ID). Placement turns
//! them into real ones.

use std::collections::{BTreeMap, BTreeSet};

use ld_ir::{
    Button, ButtonId, Condition, Disc, Life, MAX_STATES_CHECKED, Scene, SourceRect, VariableId,
};
use ld_media::FrameGeometry;

use crate::adjacency::{Adjacency, Direction, Links, SceneOverrides, layout_with};
use crate::code::Code;
use crate::limits::{Limits, SKIP_AFTER_MILLIS, menu_commands};
use crate::program::{Command, CompileError, Menu, MenuButton, MenuRef, Pgc, ShownLook};
use crate::registers::{ProgramRegister, Set, SetOp};

/// The provisional titleset of a jump to one of the scene's own menus.
pub const LOCAL: u32 = 0;
/// The provisional titleset of a jump to the entry of the scene whose ID is `menu`.
pub const ENTER: u32 = u32::MAX;

/// A jump to the scene's own menu `menu`, counted from 1.
pub(crate) fn local(menu: usize) -> Command {
    Command::JumpMenu(MenuRef {
        titleset: LOCAL,
        menu: u32::try_from(menu).expect("a scene has few menus"),
    })
}

/// The ID of the button that skips a scene's clips, which no IR button has.
pub const SKIP: ButtonId = ButtonId(u32::MAX);

/// A program chain of `pre` commands only.
fn commands_only(scene: &Scene, pre: Vec<Command>) -> Menu {
    Menu {
        scene: scene.id,
        still: None,
        default_button: 0,
        buttons: Vec::new(),
        pre,
        post: Vec::new(),
        clips: Vec::new(),
        sound: None,
    }
}

/// What one of the scene's still menus shows: the still of a variant (or the
/// scene's own still if none), and which buttons, by index.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Look {
    variant: Option<usize>,
    shown: Vec<bool>,
}

/// The menus of a scene, with provisional jumps.
pub struct SceneMenus<'a> {
    scene: &'a Scene,
    disc: &'a Disc,
    code: Option<Code<'a>>,
    limits: &'a Limits,
    /// The scene's menus: one per look first, then chains of commands.
    pub menus: Vec<Menu>,
    /// The menu that entering the scene shows, counted from 1.
    pub entry: usize,
    /// The menu that shows the scene again without entering it, in whatever look the
    /// state gives, counted from 1: the one look's menu, or the chain that picks the
    /// look without running `on_enter`. The pause menu goes back to it.
    pub resume: usize,
    /// The chain of the disc's opening, counted from 1, which first play goes to: the
    /// entry scene's, if the disc has an opening.
    pub opening: Option<usize>,
    looks: Vec<Look>,
    /// What the scene's menus first store, if anything: its number in the scene
    /// register.
    store: Option<Command>,
    /// The frame's geometry, for the button that skips clips.
    geometry: Option<FrameGeometry>,
    /// The chains of clips that buttons play before their move, by the clips and the
    /// command after them.
    transitions: Vec<(Vec<ld_ir::Clip>, Vec<Command>, usize)>,
    /// The menu of each look that plays its cue's clip with the look's buttons, then
    /// shows the look, counted from 1; none for a look without one.
    cue_menus: Vec<Option<usize>>,
}

impl<'a> SceneMenus<'a> {
    /// The menus of `scene` of `disc`, whose state is in `code` (none for a stateless
    /// disc), laid out from `full` (the layout of all its buttons) with `overrides`
    /// and `geometry`. With a `number`, each look's menu first stores it in the scene
    /// register (`g0`), and the scene has a [`resume`](Self::resume) menu that does
    /// not run `on_enter`. With `keep`, only the looks it lists have menus, unless it
    /// lists none the scene can have.
    #[allow(
        clippy::too_many_arguments,
        reason = "each is one input of the scene's menus"
    )]
    pub fn build(
        scene: &'a Scene,
        disc: &'a Disc,
        code: Option<Code<'a>>,
        limits: &'a Limits,
        full: &Adjacency,
        overrides: &SceneOverrides,
        geometry: &FrameGeometry,
        number: Option<u16>,
        keep: Option<&BTreeSet<ShownLook>>,
    ) -> Result<Self, CompileError> {
        let mut looks = looks(scene, disc)?;
        // A scene may have more buttons than a menu holds, as long as no look shows more.
        let most = looks
            .iter()
            .map(|l| l.shown.iter().filter(|&&s| s).count())
            .max()
            .unwrap_or(0);
        if most > limits.buttons_per_menu {
            return Err(CompileError::TooManyButtons {
                scene: scene.id,
                buttons: most,
                max: limits.buttons_per_menu,
            });
        }
        // What a look's menu shows, or with `cue` its cue's menu.
        let shows = |look: &Look, cue: bool| {
            let (still, motion, c, sound) =
                look.variant
                    .map_or((scene.still, scene.motion, scene.cue, scene.sound), |v| {
                        let v = &scene.variants[v];
                        (v.still, v.motion, v.cue, v.sound)
                    });
            let clip = if cue { c.and_then(|c| c.clip) } else { motion };
            // A cue's menu plays its clip; the look's own holds its sound, if still.
            let sound = sound.filter(|_| !cue && motion.is_none());
            ShownLook {
                still,
                buttons: scene
                    .buttons
                    .iter()
                    .zip(&look.shown)
                    .filter(|&(_, &s)| s)
                    .map(|(b, _)| b.id)
                    .collect(),
                clips: clip.iter().map(|c| c.media).collect(),
                sound: sound.map(|s| s.media),
            }
        };
        // Whether a look's cue has its menu: always, unless `keep` lists the looks to
        // keep, when only the cues it lists do.
        let mut keep_cues: Option<&BTreeSet<ShownLook>> = None;
        if let Some(keep) = keep {
            let kept: Vec<Look> = looks
                .iter()
                .filter(|l| keep.contains(&shows(l, false)))
                .cloned()
                .collect();
            if !kept.is_empty() {
                looks = kept;
                keep_cues = Some(keep);
            }
        }
        let mut built = SceneMenus {
            scene,
            disc,
            code,
            limits,
            menus: Vec::new(),
            entry: 1,
            resume: 1,
            opening: None,
            looks,
            store: None,
            geometry: Some(*geometry),
            transitions: Vec::new(),
            cue_menus: Vec::new(),
        };
        let store = number
            .map(|n| Command::Set(Set::constant(ProgramRegister::Scene.gprm(), SetOp::Mov, n)));
        built.store = store;
        for (index, look) in built.looks.iter().enumerate() {
            let (still, motion, sound) =
                look.variant
                    .map_or((scene.still, scene.motion, scene.sound), |v| {
                        let v = &scene.variants[v];
                        (v.still, v.motion, v.sound)
                    });
            let mut menu = commands_only(scene, store.into_iter().collect());
            menu.still = Some(still);
            if let Some(motion) = motion {
                // The look's motion plays over and over: its end comes back to it.
                menu.clips = vec![motion];
                menu.post = vec![local(index + 1)];
            } else {
                // A still look holds its sound under the still.
                menu.sound = sound;
            }
            built.menus.push(menu);
        }
        // A look whose cue has a clip has a menu more, which plays the clip over the
        // look with its buttons (given below) and then shows the look.
        for index in 0..built.looks.len() {
            let cue = built.cue(index);
            let kept = keep_cues.is_none_or(|k| k.contains(&shows(&built.looks[index], true)));
            let menu = cue.and_then(|c| c.clip).filter(|_| kept).map(|clip| {
                let mut menu = commands_only(scene, store.into_iter().collect());
                menu.still = built.menus[index].still;
                menu.clips = vec![clip];
                menu.post = vec![local(index + 1)];
                menu
            });
            let number = menu.map(|m| {
                built.menus.push(m);
                built.menus.len()
            });
            built.cue_menus.push(number);
        }
        let cues = built.cue_menus.iter().any(Option::is_some)
            || (0..built.looks.len()).any(|l| built.cue(l).is_some());

        let on_enter = match &built.code {
            Some(code) => code.effects(&scene.on_enter)?,
            None => Vec::new(),
        };
        let resumes = number.is_some();
        let (entry, show, resume) = if built.looks.len() == 1 && on_enter.is_empty() && !cues {
            (1, 1, 1)
        } else {
            let all: Vec<usize> = (0..built.looks.len()).collect();
            let select = if built.looks.len() > 1 {
                built.select(all.clone(), 0, false)?
            } else {
                vec![local(1)]
            };
            // Entering the scene starts the music of the look it shows.
            let arrive = if !cues {
                select.clone()
            } else if built.looks.len() > 1 {
                built.select(all, 0, true)?
            } else {
                built.arrive(0)?
            };
            let mut first = on_enter.clone();
            first.extend(arrive.iter().copied());
            let entry = built.chain(first)?;
            let effects_only = scene.buttons.iter().any(|b| b.action.go_to.is_none());
            if on_enter.is_empty() && !cues {
                (entry, entry, entry)
            } else if built.looks.len() == 1 {
                (entry, 1, 1)
            } else if effects_only || resumes || cues {
                let picks = built.chain(select)?;
                (entry, if effects_only { picks } else { entry }, picks)
            } else {
                (entry, entry, entry)
            }
        };
        // The scene's clips play on entering it, before its look: a chain of them, which
        // goes on to the entry above, with a button that skips them if one is long.
        let entry = if scene.clips.is_empty() {
            entry
        } else {
            built.clip_chain(&scene.clips, vec![local(entry)])
        };
        // The disc's opening plays on first play, before the entry scene's entry.
        if disc.entry == scene.id && !disc.opening.is_empty() {
            built.opening = Some(built.clip_chain(&disc.opening, vec![local(entry)]));
        }
        built.entry = entry;
        built.resume = resume;

        for index in 0..built.looks.len() {
            let look = built.looks[index].clone();
            let shown: Vec<&Button> = scene
                .buttons
                .iter()
                .zip(&look.shown)
                .filter(|&(_, &s)| s)
                .map(|(b, _)| b)
                .collect();
            let adjacency = if shown.len() == scene.buttons.len() {
                Some(full.clone())
            } else if shown.is_empty() {
                None
            } else {
                Some(layout_shown(scene, &shown, overrides)?)
            };
            let numbers: BTreeMap<ButtonId, u32> = shown.iter().map(|b| b.id).zip(1..).collect();
            let mut buttons = Vec::new();
            for b in &shown {
                let rect = geometry
                    .button_rect(b.rect)
                    .ok_or(CompileError::InvisibleButton {
                        scene: scene.id,
                        button: b.id,
                    })?;
                let number = numbers[&b.id];
                let to = |d| {
                    adjacency
                        .as_ref()
                        .and_then(|a| a.neighbour(b.id, d))
                        .map_or(number, |n| numbers[&n])
                };
                let (before, command) = built.button(b, entry, show)?;
                buttons.push(MenuButton {
                    number,
                    source: b.id,
                    rect,
                    up: to(Direction::Up),
                    down: to(Direction::Down),
                    left: to(Direction::Left),
                    right: to(Direction::Right),
                    before,
                    command,
                });
            }
            let default_button = adjacency.map_or(0, |a| numbers[&a.default]);
            if let Some(cue) = built.cue_menus[index] {
                let menu = &mut built.menus[cue - 1];
                menu.default_button = default_button;
                menu.buttons.clone_from(&buttons);
            }
            let menu = &mut built.menus[index];
            menu.default_button = default_button;
            menu.buttons = buttons;
        }
        Ok(built)
    }

    /// The menus of a scene of the disc's own: `menus`, already built, then chains of
    /// `commands`, which entering the scene runs and which may jump to `menus` (counted
    /// from 1). `scene` names the chains.
    pub fn commands(
        scene: &'a Scene,
        disc: &'a Disc,
        limits: &'a Limits,
        menus: Vec<Menu>,
        commands: Vec<Command>,
    ) -> Result<Self, CompileError> {
        let mut built = Self::chains(scene, disc, limits, menus);
        built.entry = built.chain(commands)?;
        built.resume = built.entry;
        Ok(built)
    }

    /// The menus of a scene of the disc's own: `menus`, already built, to which the
    /// caller adds chains ([`chain`](Self::chain)) and sets the
    /// [`entry`](Self::entry) and [`resume`](Self::resume) menus, menu 1 until then.
    pub fn chains(scene: &'a Scene, disc: &'a Disc, limits: &'a Limits, menus: Vec<Menu>) -> Self {
        SceneMenus {
            scene,
            disc,
            code: None,
            limits,
            menus,
            entry: 1,
            resume: 1,
            opening: None,
            looks: Vec::new(),
            store: None,
            geometry: None,
            transitions: Vec::new(),
            cue_menus: Vec::new(),
        }
    }

    /// Adds a chain that plays `clips`, then runs `post`, the last of which is a jump,
    /// with a button over the whole picture that runs `post` at once if one of them is
    /// long, and returns its number, counted from 1.
    fn clip_chain(&mut self, clips: &[ld_ir::Clip], post: Vec<Command>) -> usize {
        let scene = self.scene;
        let mut menu = commands_only(scene, self.store.into_iter().collect());
        menu.clips = clips.to_vec();
        menu.post.clone_from(&post);
        let (&command, before) = post.split_last().expect("a chain ends in a jump");
        if clips.iter().any(|c| c.millis > SKIP_AFTER_MILLIS) {
            let size = scene.source_size;
            let whole = SourceRect {
                left: 0,
                top: 0,
                right: i32::try_from(size.width).unwrap_or(i32::MAX),
                bottom: i32::try_from(size.height).unwrap_or(i32::MAX),
            };
            let rect = self
                .geometry
                .expect("a scene of the disc's own has its geometry")
                .button_rect(whole)
                .expect("a still with pixels shows its whole");
            menu.default_button = 1;
            menu.buttons = vec![MenuButton {
                number: 1,
                source: SKIP,
                rect,
                up: 1,
                down: 1,
                left: 1,
                right: 1,
                before: before.to_vec(),
                command,
            }];
        }
        self.menus.push(menu);
        self.menus.len()
    }

    fn pgc(&self) -> Pgc {
        Pgc::Menu(self.scene.id)
    }

    /// The commands of button `b`: its effects, the resets of the variables its move
    /// enters from outside, and the jump to its target's entry, or to `show` if it
    /// has none; or, if it has clips, the jump to a chain that plays them and then
    /// does all that. `entry` is the scene's own entry.
    fn button(
        &mut self,
        b: &Button,
        entry: usize,
        show: usize,
    ) -> Result<(Vec<Command>, Command), CompileError> {
        let mut before = match &self.code {
            Some(code) => code.effects(&b.action.effects)?,
            None => Vec::new(),
        };
        // The resets of the variables the move enters, which a chain of the button's
        // clips runs after them, as play leaves the scene.
        let mut resets = Vec::new();
        let here = self.scene.id;
        let command = match b.action.go_to {
            None => local(show),
            Some(to) => {
                if let Some(code) = &self.code {
                    for v in &self.disc.variables {
                        if let Life::Local(list) = &v.life
                            && list.contains(&to)
                            && !list.contains(&here)
                        {
                            resets.extend(code.reset(v.id));
                        }
                    }
                }
                if to == here {
                    local(entry)
                } else {
                    Command::JumpMenu(MenuRef {
                        titleset: ENTER,
                        menu: to.0,
                    })
                }
            }
        };
        if b.action.clips.is_empty() {
            before.extend(resets);
            return Ok((before, command));
        }
        // A chain runs the effects too, after the clips: until they have played the
        // state is the scene's own, so that a pause during them resumes the scene as it
        // was before the button.
        let mut after = before;
        after.extend(resets);
        after.push(command);
        let known = self
            .transitions
            .iter()
            .find(|(clips, post, _)| *clips == b.action.clips && *post == after);
        let chain = match known {
            Some(&(_, _, chain)) => chain,
            None => {
                let chain = self.clip_chain(&b.action.clips, after.clone());
                self.transitions
                    .push((b.action.clips.clone(), after, chain));
                chain
            }
        };
        Ok((Vec::new(), local(chain)))
    }

    /// Whether the condition numbered `j` (the variants' conditions, then those of
    /// the buttons that have one) holds in `look`: `None` if it does not matter.
    fn holds_in(&self, look: &Look, j: usize) -> Option<bool> {
        let variants = self.scene.variants.len();
        if j < variants {
            return match look.variant {
                Some(v) if j < v => Some(false),
                Some(v) if j == v => Some(true),
                Some(_) => None,
                None => Some(false),
            };
        }
        let button = self.guarded()[j - variants];
        Some(look.shown[button])
    }

    /// The indices of the buttons that have a condition.
    fn guarded(&self) -> Vec<usize> {
        let buttons = self.scene.buttons.iter().enumerate();
        buttons
            .filter(|(_, b)| b.when.is_some())
            .map(|(i, _)| i)
            .collect()
    }

    fn condition(&self, j: usize) -> &'a Condition {
        let scene = self.scene;
        match scene.variants.get(j) {
            Some(v) => &v.when,
            None => {
                let button = self.guarded()[j - scene.variants.len()];
                scene.buttons[button]
                    .when
                    .as_ref()
                    .expect("a guarded button")
            }
        }
    }

    /// The cue of look `index`: its variant's, or the scene's own still's.
    fn cue(&self, index: usize) -> Option<ld_ir::Cue> {
        match self.looks[index].variant {
            Some(v) => self.scene.variants[v].cue,
            None => self.scene.cue,
        }
    }

    /// The commands that show look `index` on entering the scene: if its cue's music is
    /// not the music playing, they set it and jump to the menu that plays the cue's clip
    /// over the look (if it has one); otherwise, or with no cue, to the look's menu.
    fn arrive(&mut self, index: usize) -> Result<Vec<Command>, CompileError> {
        let Some(cue) = self.cue(index) else {
            return Ok(vec![local(index + 1)]);
        };
        let code = self.code.expect("a scene with a cue has state");
        let set = code.effects(&[ld_ir::Effect::Set {
            variable: cue.variable,
            value: cue.music,
        }])?;
        let Some(menu) = self.cue_menus[index] else {
            let mut out = set;
            out.push(local(index + 1));
            return Ok(out);
        };
        let playing = Condition::equals(cue.variable, cue.music);
        let mut out = code.when(&playing, vec![local(index + 1)], &mut |long| {
            Ok(local(self.chain(long)?))
        })?;
        out.extend(set);
        out.push(local(menu));
        Ok(out)
    }

    /// The commands that jump to the menu of whichever of `looks` the state shows,
    /// testing the conditions from the one numbered `j` on; on `entering` the scene,
    /// starting the look's music as [`arrive`](Self::arrive) does.
    fn select(
        &mut self,
        looks: Vec<usize>,
        j: usize,
        entering: bool,
    ) -> Result<Vec<Command>, CompileError> {
        let conditions = self.scene.variants.len() + self.guarded().len();
        let split = (j..conditions).find(|&k| {
            let says = |want| {
                looks
                    .iter()
                    .any(|&l| self.holds_in(&self.looks[l], k) == Some(want))
            };
            says(true) && says(false)
        });
        let Some(k) = split else {
            // The looks differ in some condition, so only one is left.
            debug_assert_eq!(looks.len(), 1, "looks that no condition tells apart");
            if entering {
                return self.arrive(looks[0]);
            }
            return Ok(vec![local(looks[0] + 1)]);
        };
        let (yes, no): (Vec<usize>, Vec<usize>) = (
            looks
                .iter()
                .copied()
                .filter(|&l| self.holds_in(&self.looks[l], k) != Some(false))
                .collect(),
            looks
                .iter()
                .copied()
                .filter(|&l| self.holds_in(&self.looks[l], k) != Some(true))
                .collect(),
        );
        let body = self.select(yes, k + 1, entering)?;
        let rest = self.select(no, k + 1, entering)?;
        let code = self.code.expect("a scene with several looks has state");
        let condition = self.condition(k);
        let mut out = code.when(condition, body, &mut |long| Ok(local(self.chain(long)?)))?;
        out.extend(rest);
        Ok(out)
    }

    /// The cost of a chain of `pre` commands only.
    fn chain_cost(&self, pre: &[Command]) -> usize {
        let menu = commands_only(self.scene, pre.to_vec());
        provisional_commands(&menu, self.limits)
    }

    /// Puts `code` in chains of commands only, each linking to the next, and returns
    /// the first, counted from 1 among the scene's menus. Each chain holds as much as
    /// fits; a block that does not fit in a chain of its own has its commands moved to
    /// one more chain, which it jumps to. If those commands can go on after their end
    /// (the later tests of an `and`, when one fails), the moved chain ends in a jump to
    /// a new chain holding what follows the block, as the block's own chain does.
    pub fn chain(&mut self, code: Vec<Command>) -> Result<usize, CompileError> {
        let max = self.limits.commands_per_pgc;
        let items = items(&code);
        self.menus.push(commands_only(self.scene, Vec::new()));
        let first = self.menus.len();
        let mut at = first;
        let mut current: Vec<Command> = Vec::new();
        let count = items.len();
        for (n, item) in items.into_iter().enumerate() {
            let last = n + 1 == count;
            let mut item = item;
            // The chain the moved commands go on to, if they go on.
            let mut then_next = None;
            loop {
                let mut candidate = current.clone();
                candidate.extend(item.iter().copied());
                if !last {
                    candidate.push(local(1));
                }
                let cost = self.chain_cost(&candidate);
                if cost <= max {
                    current.extend(item);
                    if let Some(next) = then_next {
                        current.push(local(next));
                        self.menus[at - 1].pre = std::mem::take(&mut current);
                        at = next;
                    }
                    break;
                }
                if current.is_empty() {
                    match item.as_slice() {
                        [Command::If { test, .. }, body @ ..] if body.len() > 1 => {
                            let test = *test;
                            let mut body = body.to_vec();
                            if !last && goes_on(&body) {
                                self.menus.push(commands_only(self.scene, Vec::new()));
                                let next = self.menus.len();
                                body.push(local(next));
                                then_next = Some(next);
                            }
                            let moved = self.chain(body)?;
                            item = vec![Command::If { test, then: 1 }, local(moved)];
                            continue;
                        }
                        _ => {
                            return Err(CompileError::TooManyCommands {
                                pgc: self.pgc(),
                                commands: cost,
                                max,
                            });
                        }
                    }
                }
                self.menus.push(commands_only(self.scene, Vec::new()));
                let next = self.menus.len();
                current.push(local(next));
                self.menus[at - 1].pre = std::mem::take(&mut current);
                at = next;
            }
        }
        self.menus[at - 1].pre = current;
        Ok(first)
    }

    /// Moves the commands of the button of the scene's menu `index` (counted from 0)
    /// numbered `number` into a chain of their own, which the button jumps to.
    pub fn spill(&mut self, index: usize, number: u32) -> Result<(), CompileError> {
        let button = self.menus[index]
            .buttons
            .iter()
            .position(|b| b.number == number)
            .expect("the button exists");
        let commands = self.menus[index].buttons[button].commands();
        let chain = self.chain(commands)?;
        let b = &mut self.menus[index].buttons[button];
        b.before.clear();
        b.command = local(chain);
        Ok(())
    }
}

/// The number of commands of `menu` before it is placed: jumps within the scene
/// count as jumps within a titleset, jumps to other scenes as jumps to another.
pub fn provisional_commands(menu: &Menu, limits: &Limits) -> usize {
    menu_commands(
        menu,
        MenuRef {
            titleset: LOCAL,
            menu: 0,
        },
        limits.authoring,
    )
}

/// Whether running `code` can go on after its end: whether it does not end in a jump
/// that is always taken.
fn goes_on(code: &[Command]) -> bool {
    !matches!(
        items(code).last().map(Vec::as_slice),
        Some([Command::JumpMenu(_)])
    )
}

/// The top-level items of `code`: single commands, and blocks with their test.
fn items(code: &[Command]) -> Vec<Vec<Command>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < code.len() {
        let end = match code[i] {
            Command::If { then, .. } => (i + 1 + usize::from(then)).min(code.len()),
            _ => i + 1,
        };
        out.push(code[i..end].to_vec());
        i = end;
    }
    out
}

/// Lays out the buttons `shown` of `scene` with the overrides that concern them.
fn layout_shown(
    scene: &Scene,
    shown: &[&Button],
    overrides: &SceneOverrides,
) -> Result<Adjacency, CompileError> {
    let ids: BTreeSet<ButtonId> = shown.iter().map(|b| b.id).collect();
    let keep = |id: Option<ButtonId>| id.filter(|b| ids.contains(b));
    let filtered = SceneOverrides {
        default: keep(overrides.default),
        links: overrides
            .links
            .iter()
            .filter(|(from, _)| ids.contains(from))
            .map(|(&from, l)| {
                let links = Links {
                    up: keep(l.up),
                    down: keep(l.down),
                    left: keep(l.left),
                    right: keep(l.right),
                };
                (from, links)
            })
            .collect(),
    };
    let mut sub = scene.clone();
    sub.buttons = shown.iter().map(|&b| b.clone()).collect();
    Ok(layout_with(&sub, &filtered)?)
}

/// The values of a variable that tell apart every way the conditions `read` can
/// compare it: where some comparison changes, and, if bits are tested, the first value
/// of each set of the bits tested within each stretch between those.
fn telling_values(variable: VariableId, values: u16, read: &[&Condition]) -> Vec<u16> {
    fn walk(c: &Condition, v: VariableId, points: &mut BTreeSet<u32>, bits: &mut u16) {
        match c {
            Condition::Compare {
                variable, value, ..
            } if *variable == v => {
                points.insert(u32::from(*value));
                points.insert(u32::from(*value) + 1);
            }
            Condition::AnyBits { variable, mask } if *variable == v => *bits |= mask,
            Condition::And(list) | Condition::Or(list) => {
                for c in list {
                    walk(c, v, points, bits);
                }
            }
            Condition::Not(c) => walk(c, v, points, bits),
            _ => {}
        }
    }
    let mut points = BTreeSet::from([0u32]);
    let mut bits = 0;
    for c in read {
        walk(c, variable, &mut points, &mut bits);
    }
    if bits != 0 {
        let mut seen = BTreeSet::new();
        return (0..values)
            .filter(|&v| {
                let stretch = points.range(..=u32::from(v)).count();
                seen.insert((stretch, v & bits))
            })
            .collect();
    }
    points
        .into_iter()
        .filter(|&p| p < u32::from(values))
        .map(|p| u16::try_from(p).expect("below a u16"))
        .collect()
}

/// Every look `scene` of `disc` can have: which variant's still it shows and which
/// buttons, for some values of the variables its conditions read, in order.
fn looks(scene: &Scene, disc: &Disc) -> Result<Vec<Look>, CompileError> {
    let mut read: Vec<&Condition> = scene.variants.iter().map(|v| &v.when).collect();
    read.extend(scene.buttons.iter().filter_map(|b| b.when.as_ref()));
    if read.is_empty() {
        return Ok(vec![Look {
            variant: None,
            shown: vec![true; scene.buttons.len()],
        }]);
    }
    let mut variables = BTreeSet::new();
    for c in &read {
        c.variables(&mut variables);
    }
    let candidates: Vec<(VariableId, Vec<u16>)> = variables
        .into_iter()
        .map(|v| {
            let values = disc
                .variable(v)
                .expect("a valid disc has every variable")
                .values;
            (v, telling_values(v, values, &read))
        })
        .collect();
    let states = candidates
        .iter()
        .try_fold(1u64, |n, (_, c)| n.checked_mul(c.len() as u64))
        .unwrap_or(u64::MAX);
    if states > MAX_STATES_CHECKED {
        return Err(CompileError::TooManyStates {
            scene: scene.id,
            states,
            max: MAX_STATES_CHECKED,
        });
    }
    let mut found = BTreeSet::new();
    let mut at = vec![0usize; candidates.len()];
    loop {
        let value = |v: VariableId| {
            candidates
                .iter()
                .zip(&at)
                .find(|((id, _), _)| *id == v)
                .map_or(0, |((_, c), &i)| c[i])
        };
        found.insert(Look {
            variant: scene.variants.iter().position(|v| v.when.holds(&value)),
            shown: scene.buttons.iter().map(|b| b.shown_in(&value)).collect(),
        });
        // Count up from the last variable.
        let mut k = candidates.len();
        loop {
            if k == 0 {
                return Ok(found.into_iter().collect());
            }
            k -= 1;
            at[k] += 1;
            if at[k] < candidates[k].1.len() {
                break;
            }
            at[k] = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ld_ir::Comparison;

    #[test]
    fn telling_values_keep_one_value_per_way_the_conditions_read_it() {
        let v = VariableId(1);
        let bit = Condition::AnyBits {
            variable: v,
            mask: 0b10_0000,
        };
        let below = Condition::Compare {
            variable: v,
            op: Comparison::Lt,
            value: 64,
        };
        assert_eq!(telling_values(v, 128, &[&below]), [0, 64, 65]);
        assert_eq!(telling_values(v, 128, &[&bit]), [0, 32]);
        assert_eq!(telling_values(v, 128, &[&bit, &below]), [0, 32, 64, 65, 96]);
        assert_eq!(telling_values(VariableId(2), 128, &[&bit]), [0]);
    }
}
