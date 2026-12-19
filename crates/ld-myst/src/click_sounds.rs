//! The sounds a click plays: the sound opcodes of a hotspot's script (24, 27, 31, 41,
//! 42) and the sounds some age handlers take as arguments, heard as the game hears them.
//!
//! The game has one channel for these sounds: a sound started cuts off the one playing.
//! A sound is heard if the script lets time pass before the next one starts (it waits
//! for it, pauses, runs a transition or a handler), and is then played whole on the
//! disc; one cut off at once is not heard. The last plays on to its end. Where the
//! script plays a movie (its first handler call, or a movie record's), each sound is
//! placed by it: heard before the movie starts ([`At::Before`]), playing on as the
//! movie starts ([`At::With`]), or started after it ([`At::After`]).
//!
//! The lowering gives each button the sounds of its script's branch, first as marks
//! among its clips ([`mark`]); once every other clip is in place, [`lower_click_sounds`]
//! turns them into clips: a sound held over a look for as long as it plays, or one mixed
//! into the movie it plays with (`docs/lowering.md`, Click sounds).

use std::collections::{BTreeMap, BTreeSet};

use ld_cache::Digest;
use ld_ir::{
    Button, ButtonId, Clip, ContentHash, Disc, Effect, Life, MediaKind, MediaRef, Scene, SceneId,
    VariableId,
};
use ld_mohawk::{Opcode, ScriptEntry};

use crate::Stack;
use crate::clips::{ClipBackdrop, ClipPlace, ClipSound, ClipSource, ClipSpan};
use crate::lower_state::BUTTON_ID_STEP;

/// Where a sound of a click plays, by the movie its script plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum At {
    /// Heard before the movie starts, or in a script that plays none.
    Before,
    /// Playing on as the movie starts.
    With,
    /// Started once the movie has started.
    After,
}

/// A sound a click plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ClickSound {
    /// The sound, by the ID scripts name it by.
    pub id: u16,
    /// Where it plays.
    pub at: At,
}

/// When a handler's sound argument plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Plays {
    /// Whenever the handler runs.
    Always,
    /// Only where the handler changes something.
    OnChange,
}

/// The age handlers that play a sound named by an argument on a click, by archive and
/// handler: the argument's position, and when it plays (`docs/handlers.md`).
const HANDLER_SOUNDS: &[(&str, u16, usize, Plays)] = &[
    // Myst Island: a courtyard box raising or sinking the ship, the dock switch
    // opening and shutting the vault, a page put into a brother's book, the clock
    // tower's button raising the gears, the observatory's go button.
    ("myst", 105, 0, Plays::OnChange),
    ("myst", 113, 0, Plays::OnChange),
    ("myst", 114, 0, Plays::OnChange),
    ("myst", 115, 2, Plays::OnChange),
    ("myst", 116, 0, Plays::OnChange),
    ("myst", 133, 0, Plays::OnChange),
    // Channelwood: the pipe bridge, and a lever with no water to work it.
    ("channel", 101, 0, Plays::Always),
    ("channel", 129, 0, Plays::Always),
    // Selenitic: the receiver's source buttons.
    ("selen", 105, 0, Plays::Always),
    ("selen", 106, 0, Plays::Always),
    ("selen", 107, 0, Plays::Always),
    ("selen", 108, 0, Plays::Always),
    ("selen", 109, 0, Plays::Always),
];

/// The sound handler `number` of `stack` plays on a click, named by `entry`'s
/// arguments, and when.
pub(crate) fn handler_sound(stack: &str, number: u16, entry: &ScriptEntry) -> Option<(u16, Plays)> {
    let &(_, _, arg, plays) = HANDLER_SOUNDS
        .iter()
        .find(|h| h.0 == stack && h.1 == number)?;
    let id = *entry.args.get(arg)?;
    (id != 0).then_some((id, plays))
}

/// A sound started and not yet over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Playing {
    id: u16,
    /// Whether time has passed since it started.
    heard: bool,
}

/// The sounds a script's entries have played so far, in one branch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hearing {
    sounds: Vec<ClickSound>,
    playing: Option<Playing>,
    /// Whether the movie has started.
    movie: bool,
}

impl Hearing {
    fn keep(&mut self, id: u16) {
        let at = if self.movie { At::After } else { At::Before };
        self.sounds.push(ClickSound { id, at });
    }

    /// The sound playing stops: kept if it was heard.
    fn cut(&mut self) {
        if let Some(p) = self.playing.take()
            && p.heard
        {
            self.keep(p.id);
        }
    }

    /// Sound `id` starts, cutting off the one playing.
    pub(crate) fn start(&mut self, id: u16) {
        self.cut();
        if id != 0 {
            self.playing = Some(Playing { id, heard: false });
        }
    }

    /// The script waits for the sound playing to end.
    fn wait(&mut self) {
        if let Some(p) = self.playing.take() {
            self.keep(p.id);
        }
    }

    /// Time passes: the sound playing is heard.
    fn pass(&mut self) {
        if let Some(p) = &mut self.playing {
            p.heard = true;
        }
    }

    /// A handler runs, or a movie record's movie plays: the first starts the movie.
    pub(crate) fn movie(&mut self) {
        if self.movie {
            self.pass();
            return;
        }
        if let Some(p) = self.playing.take() {
            self.sounds.push(ClickSound {
                id: p.id,
                at: At::With,
            });
        }
        self.movie = true;
    }

    /// What the entry does to the sounds, but for a sound chosen by a variable (opcode
    /// 31), which [`chosen`] gives, and a handler's own sound.
    pub(crate) fn hear(&mut self, entry: &ScriptEntry) {
        let arg = |i: usize| entry.args.get(i).copied().unwrap_or(0);
        match entry.opcode {
            Opcode::PlaySound => self.start(arg(0)),
            Opcode::PlaySoundAndWait => {
                self.start(arg(0));
                self.wait();
            }
            Opcode::ChangeCardWithSound => {
                self.start(arg(1));
                self.pass();
            }
            Opcode::Unknown(42) => {
                self.start(arg(0));
                self.pass();
            }
            Opcode::WaitForSound => self.wait(),
            Opcode::Pause => self.pass(),
            // Resuming the background sound stops the sound; so does linking.
            Opcode::Unknown(32) | Opcode::ChangeStack => self.cut(),
            Opcode::Handler(_) | Opcode::Unknown(9) => self.movie(),
            _ => {}
        }
    }

    /// The sounds heard, once the script is over: the one playing plays on.
    pub(crate) fn sounds(&self) -> Vec<ClickSound> {
        let mut done = self.clone();
        if let Some(p) = done.playing.take() {
            done.keep(p.id);
        }
        done.sounds
    }
}

/// The sound opcode 31 plays for each value of its variable: argument *v* for value
/// *v*, none for a 0 argument or past the end.
pub(crate) fn chosen(entry: &ScriptEntry, value: u16) -> u16 {
    entry.args.get(usize::from(value)).copied().unwrap_or(0)
}

/// The name of the mark that stands for `sound` among a button's clips until
/// [`lower_click_sounds`] makes its clips.
fn mark_hash(sound: ClickSound) -> ContentHash {
    let text = format!("click sound\n{:?}\n{}\n", sound.at, sound.id);
    ContentHash(Digest::of_bytes(text.as_bytes()).0)
}

/// The mark that stands for `sound` among a button's clips, and its name.
pub(crate) fn mark(sound: ClickSound) -> Clip {
    Clip {
        media: MediaRef {
            hash: mark_hash(sound),
            kind: MediaKind::Clip,
        },
        millis: 1,
    }
}

/// The marks of `sounds`, by name.
pub(crate) fn marks<'a>(
    sounds: impl IntoIterator<Item = &'a ClickSound>,
) -> BTreeMap<ContentHash, ClickSound> {
    sounds.into_iter().map(|&s| (mark_hash(s), s)).collect()
}

/// What [`lower_click_sounds`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sounded {
    /// The buttons that play a click's sounds.
    pub buttons: usize,
    /// The buttons whose sounds were left out: their looks depend on too much state.
    pub left: usize,
}

/// Turns the marks among the clips of `disc`'s buttons (`marks` names them) into the
/// clips that play their sounds, and adds how to make each to `sources`: with no movie,
/// each sound held over the look the button arrives on, in order; with one, those heard
/// before it held over the look the button is pressed on, those playing on as it starts
/// mixed into its first clip, and those after it held over the look arrived on. Where
/// those looks differ between the states the button is shown in, it becomes copies, as
/// for the movies' clips. `lengths` gives each sound by the ID scripts name it by: the
/// `MSND` resource it is and how many milliseconds it plays; a sound it does not have
/// is left out.
pub(crate) fn lower_click_sounds(
    stack: &Stack,
    disc: &mut Disc,
    marks: &BTreeMap<ContentHash, ClickSound>,
    lengths: &BTreeMap<u16, (u16, u32)>,
    sources: &mut BTreeMap<ContentHash, ClipSource>,
) -> Sounded {
    let mut done = Sounded::default();
    for index in 0..disc.scenes.len() {
        let scene = disc.scenes[index].id;
        if !disc.scenes[index].buttons.iter().any(|b| {
            b.action
                .clips
                .iter()
                .any(|c| marks.contains_key(&c.media.hash))
        }) {
            continue;
        }
        let mut taken: BTreeSet<ButtonId> =
            disc.scenes[index].buttons.iter().map(|b| b.id).collect();
        // The state the scene's looks and buttons read already: the copies are told
        // apart by it alone, so that the scene reads no more.
        let mut reads = BTreeSet::new();
        for v in &disc.scenes[index].variants {
            v.when.variables(&mut reads);
        }
        for b in &disc.scenes[index].buttons {
            if let Some(c) = &b.when {
                c.variables(&mut reads);
            }
        }
        let mut kept = Vec::new();
        for mut button in disc.scenes[index].buttons.clone() {
            let (marked, rest): (Vec<Clip>, Vec<Clip>) = button
                .action
                .clips
                .iter()
                .partition(|c| marks.contains_key(&c.media.hash));
            button.action.clips = rest;
            let sounds: Vec<ClickSound> = marked
                .iter()
                .map(|c| marks[&c.media.hash])
                .filter(|s| lengths.contains_key(&s.id))
                .collect();
            // A button that would only have played sounds the archive does not have
            // does nothing, and goes.
            let idle = |b: &Button| {
                b.action.effects.is_empty() && b.action.go_to.is_none() && b.action.clips.is_empty()
            };
            if sounds.is_empty() {
                if !idle(&button) {
                    kept.push(button);
                }
                continue;
            }
            let hotspot = button.id.0 % BUTTON_ID_STEP;
            let mut fresh = || {
                let mut copy = 1;
                loop {
                    let id = ButtonId(hotspot + copy * BUTTON_ID_STEP);
                    if taken.insert(id) {
                        return id;
                    }
                    copy += 1;
                }
            };
            let mut made = sounded(
                stack,
                disc,
                scene,
                button.clone(),
                &sounds,
                &reads,
                lengths,
                sources,
                &mut fresh,
            );
            // Where the look pressed on depends on too much state to hold the sounds
            // heard before a movie over it, they are mixed into the movie from its start.
            if made.is_none()
                && !button.action.clips.is_empty()
                && sounds.iter().any(|s| s.at == At::Before)
            {
                let with: Vec<ClickSound> = sounds
                    .iter()
                    .map(|&s| match s.at {
                        At::Before => ClickSound { at: At::With, ..s },
                        _ => s,
                    })
                    .collect();
                made = sounded(
                    stack,
                    disc,
                    scene,
                    button.clone(),
                    &with,
                    &reads,
                    lengths,
                    sources,
                    &mut fresh,
                );
            }
            match made {
                Some(copies) => {
                    done.buttons += 1;
                    // A copy shown in no state plays nothing.
                    kept.extend(copies.into_iter().filter(|b| !idle(b)));
                }
                None => {
                    done.left += 1;
                    if !idle(&button) {
                        kept.push(button);
                    }
                }
            }
        }
        kept.sort_by_key(|b| b.id);
        disc.scenes[index].buttons = kept;
    }
    done
}

/// `button` of scene `scene`, without its marks, as copies that play `sounds` with its
/// clips; `None` where the looks depend on too much state.
#[allow(
    clippy::too_many_arguments,
    reason = "the lowering's state, passed down from one place"
)]
fn sounded(
    stack: &Stack,
    disc: &Disc,
    scene: SceneId,
    button: Button,
    sounds: &[ClickSound],
    reads: &BTreeSet<VariableId>,
    lengths: &BTreeMap<u16, (u16, u32)>,
    sources: &mut BTreeMap<ContentHash, ClipSource>,
    fresh: &mut impl FnMut() -> ButtonId,
) -> Option<Vec<Button>> {
    let movie = button.action.clips.first().copied();
    let here = disc.scene(scene)?;
    let arrival = disc.scene(button.action.go_to.unwrap_or(scene));
    let placed = |at: At| sounds.iter().filter(move |s| movie.is_some() && s.at == at);
    let mut before: Vec<u16> = placed(At::Before).map(|s| s.id).collect();
    let with: Vec<u16> = placed(At::With).map(|s| s.id).collect();
    let mut after: Vec<u16> = match movie {
        Some(_) => placed(At::After).map(|s| s.id).collect(),
        None => sounds.iter().map(|s| s.id).collect(),
    };
    let entering = arrival
        .filter(|a| a.id != scene)
        .map(|a| Entering::new(disc, scene, a));
    // The state that chooses the look arrived on.
    let mut arrival_reads = BTreeSet::new();
    for v in arrival.iter().flat_map(|a| &a.variants) {
        v.when.variables(&mut arrival_reads);
    }
    if let Some(entering) = &entering {
        arrival_reads.retain(|v| !entering.reset.contains_key(v));
    }
    // Where the look arrived on depends on state the scene does not read (or is in
    // another age), the sounds after the press are held over the look pressed on
    // instead, before the move; or, after a movie, left out.
    if arrival.is_none() || !arrival_reads.is_subset(reads) {
        match movie {
            None => before.append(&mut after),
            Some(_) => after.clear(),
        }
    }
    if before.is_empty() && with.is_empty() && after.is_empty() {
        return None;
    }
    let rest = button.action.clips.clone();
    let mut button = button;
    button.action.clips.clear();
    let name = stack.name.clone();
    // The copies are told apart by the look pressed on, as the scene's menus are: where
    // the look arrived on differs between states the look pressed on does not tell
    // apart, the sounds after the press are held over the look pressed on instead, or,
    // after a movie, left out.
    for last in [false, true] {
        if last {
            match movie {
                None => before.append(&mut after),
                Some(_) => after.clear(),
            }
            if before.is_empty() && with.is_empty() {
                return None;
            }
        }
        // The values that choose the looks the sounds are held over, and the look
        // pressed on.
        let mut chosen_by = BTreeSet::new();
        // Sounds mixed into the movie alone hold no look.
        if !before.is_empty() || !after.is_empty() {
            for v in &here.variants {
                v.when.variables(&mut chosen_by);
            }
        }
        if !after.is_empty() {
            chosen_by.extend(arrival_reads.iter().copied());
        }
        let mut by_look: BTreeMap<ContentHash, Vec<Clip>> = BTreeMap::new();
        let mut apart = true;
        let mut made = BTreeMap::new();
        let known: &BTreeMap<ContentHash, ClipSource> = sources;
        let mut clips_in = |value: &dyn Fn(VariableId) -> u16,
                            after_value: &dyn Fn(VariableId) -> u16| {
            let arrived = |id: VariableId| match &entering {
                Some(e) => e.value(id, after_value),
                None => after_value(id),
            };
            let mut clips = Vec::new();
            for &id in &before {
                clips.push(held(&name, id, here, value, lengths, &mut made));
            }
            for (i, clip) in rest.iter().enumerate() {
                match known.get(&clip.media.hash) {
                    Some(source) if i == 0 && !with.is_empty() => {
                        let mut source = source.clone();
                        source.mixed.extend(with.iter().map(|&id| ClipSound {
                            stack: name.clone(),
                            id: lengths[&id].0,
                        }));
                        let mixed = source.clip(clip.millis);
                        made.insert(mixed.media.hash, source);
                        clips.push(mixed);
                    }
                    _ => clips.push(*clip),
                }
            }
            for &id in &after {
                let look = arrival.expect("a sound after the press has its look");
                clips.push(held(&name, id, look, &arrived, lengths, &mut made));
            }
            let pressed_on = here.still_in(&value).hash;
            if by_look.entry(pressed_on).or_insert_with(|| clips.clone()) != &clips {
                apart = false;
            }
            clips
        };
        let copies = crate::one_shots::copies(
            stack,
            disc,
            scene,
            button.clone(),
            &chosen_by,
            false,
            fresh,
            &mut clips_in,
        );
        if apart || last || after.is_empty() {
            sources.extend(made);
            return copies;
        }
    }
    None
}

/// What entering a scene from another does to the state: the variables it resets to
/// their first values, then the scene's `on_enter` effects.
struct Entering {
    reset: BTreeMap<VariableId, u16>,
    on_enter: Vec<Effect>,
    values: BTreeMap<VariableId, u16>,
}

impl Entering {
    fn new(disc: &Disc, from: SceneId, to: &Scene) -> Self {
        let reset = disc
            .variables
            .iter()
            .filter_map(|v| match &v.life {
                Life::Local(list) if list.contains(&to.id) && !list.contains(&from) => {
                    Some((v.id, v.initial))
                }
                _ => None,
            })
            .collect();
        let values = disc.variables.iter().map(|v| (v.id, v.values)).collect();
        Entering {
            reset,
            on_enter: to.on_enter.clone(),
            values,
        }
    }

    /// The value of `id` once the scene is entered, from the values `after` gives.
    fn value(&self, id: VariableId, after: &dyn Fn(VariableId) -> u16) -> u16 {
        let mut value = self.reset.get(&id).copied().unwrap_or_else(|| after(id));
        for e in self.on_enter.iter().filter(|e| e.variable() == id) {
            value = e.apply(value, self.values.get(&id).copied().unwrap_or(1));
        }
        value
    }
}

/// The clip that holds `look`, in the state `value` gives, for as long as sound `id` of
/// `stack` plays.
fn held(
    stack: &str,
    id: u16,
    look: &Scene,
    value: &dyn Fn(VariableId) -> u16,
    lengths: &BTreeMap<u16, (u16, u32)>,
    sources: &mut BTreeMap<ContentHash, ClipSource>,
) -> Clip {
    let (resource, millis) = lengths[&id];
    let source = ClipSource {
        movie: None,
        backdrop: ClipBackdrop::Still(look.still_in(&value).hash),
        place: ClipPlace::Centred,
        sound: Some(ClipSound {
            stack: stack.to_owned(),
            id: resource,
        }),
        span: ClipSpan::WHOLE,
        layers: Vec::new(),
        mixed: Vec::new(),
        cut: None,
    };
    let clip = source.clip(millis.max(1));
    sources.insert(clip.media.hash, source);
    clip
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(opcode: u16, args: &[u16]) -> ScriptEntry {
        ScriptEntry {
            target: None,
            opcode: Opcode::from_code(opcode),
            var: 0,
            args: args.to_vec(),
            tail: None,
        }
    }

    fn heard(entries: &[ScriptEntry]) -> Vec<ClickSound> {
        let mut hearing = Hearing::default();
        for e in entries {
            hearing.hear(e);
        }
        hearing.sounds()
    }

    fn sound(id: u16, at: At) -> ClickSound {
        ClickSound { id, at }
    }

    #[test]
    fn a_sound_cut_off_at_once_is_not_heard() {
        // Two sounds one after the other: the first is cut off as it starts.
        assert_eq!(
            heard(&[entry(24, &[1]), entry(29, &[]), entry(24, &[2])]),
            [sound(2, At::Before)]
        );
        // Waited for, or played while a transition runs, it is heard whole.
        assert_eq!(
            heard(&[entry(27, &[1]), entry(27, &[2]), entry(24, &[3])]),
            [
                sound(1, At::Before),
                sound(2, At::Before),
                sound(3, At::Before)
            ]
        );
        assert_eq!(
            heard(&[entry(42, &[1, 5, 6]), entry(24, &[2])]),
            [sound(1, At::Before), sound(2, At::Before)]
        );
        assert_eq!(
            heard(&[entry(24, &[1]), entry(46, &[]), entry(24, &[2])]),
            [sound(1, At::Before), sound(2, At::Before)]
        );
        // Resuming the background sound stops it.
        assert_eq!(heard(&[entry(24, &[1]), entry(32, &[])]), []);
    }

    #[test]
    fn sounds_are_placed_by_the_movie_the_script_plays() {
        // A click waited for, a sound that plays on as the movie starts, and one after.
        let sounds = heard(&[
            entry(24, &[1]),
            entry(46, &[]),
            entry(24, &[2]),
            entry(119, &[1]),
            entry(34, &[4451, 4]),
            entry(24, &[3]),
        ]);
        assert_eq!(
            sounds,
            [
                sound(1, At::Before),
                sound(2, At::With),
                sound(3, At::After)
            ]
        );
        // A sound heard after the movie, cut off by another later, is after it.
        let sounds = heard(&[
            entry(100, &[]),
            entry(24, &[1]),
            entry(39, &[500]),
            entry(24, &[2]),
        ]);
        assert_eq!(sounds, [sound(1, At::After), sound(2, At::After)]);
    }

    #[test]
    fn opcode_31_plays_the_argument_of_the_value() {
        let e = entry(31, &[0, 3494]);
        assert_eq!(chosen(&e, 0), 0);
        assert_eq!(chosen(&e, 1), 3494);
        assert_eq!(chosen(&e, 2), 0);
    }

    /// A disc of one scene, card 7, whose look shows the door (variable 1) open or shut,
    /// with a button that opens and shuts it with sound 9, and one to card 8, whose look
    /// shows the light (variable 2), with sound 10.
    fn door() -> Disc {
        use ld_ir::{Action, ButtonHint, Condition, SourceRect, SourceSize, Variable, Variant};
        let still = |n: u8| MediaRef {
            hash: ContentHash([n; 32]),
            kind: MediaKind::Still,
        };
        let variable = |id| Variable {
            id: VariableId(id),
            values: 2,
            initial: 0,
            life: Life::Game,
        };
        let rect = SourceRect {
            left: 10,
            top: 10,
            right: 50,
            bottom: 50,
        };
        let scene = |id: u32, var: u32, stills: (u8, u8), buttons| Scene {
            id: SceneId(id),
            still: still(stills.0),
            variants: vec![Variant {
                when: Condition::equals(VariableId(var), 1),
                still: still(stills.1),
                motion: None,
                cue: None,
                sound: None,
            }],
            on_enter: Vec::new(),
            buttons,
            source_size: SourceSize {
                width: 544,
                height: 333,
            },
            clips: Vec::new(),
            motion: None,
            cue: None,
            sound: None,
        };
        let button = |id, effects, go_to, sound| Button {
            id: ButtonId(id),
            rect,
            action: Action {
                effects,
                go_to,
                clips: vec![mark(sound)],
            },
            hint: ButtonHint::Use,
            when: None,
        };
        Disc {
            scenes: vec![
                scene(
                    7,
                    1,
                    (1, 2),
                    vec![
                        button(
                            0,
                            vec![Effect::Toggle {
                                variable: VariableId(1),
                            }],
                            None,
                            sound(9, At::Before),
                        ),
                        button(1, Vec::new(), Some(SceneId(8)), sound(10, At::Before)),
                    ],
                ),
                scene(8, 2, (3, 4), Vec::new()),
            ],
            entry: SceneId(7),
            variables: vec![variable(1), variable(2)],
            checkpoints: None,
            pages: None,
            opening: Vec::new(),
        }
    }

    #[test]
    fn a_click_s_sound_is_held_over_the_look_it_leaves() {
        let stack = Stack {
            name: "synth".to_owned(),
            cards: BTreeMap::new(),
        };
        let mut disc = door();
        let marked = marks(&[sound(9, At::Before), sound(10, At::Before)]);
        let lengths = BTreeMap::from([(9, (19, 700)), (10, (20, 900))]);
        let mut sources = BTreeMap::new();
        let done = lower_click_sounds(&stack, &mut disc, &marked, &lengths, &mut sources);
        assert_eq!(
            done,
            Sounded {
                buttons: 2,
                left: 0
            }
        );
        let buttons = &disc.scenes[0].buttons;
        // The door's button, a copy for each look it leaves: the door opened, or shut.
        let door: Vec<&Button> = buttons.iter().filter(|b| b.id.0 % 100 == 0).collect();
        assert_eq!(door.len(), 2);
        let mut held = BTreeSet::new();
        for b in &door {
            let [clip] = b.action.clips.as_slice() else {
                panic!("one clip");
            };
            assert_eq!(clip.millis, 700);
            let source = &sources[&clip.media.hash];
            assert_eq!(source.sound.as_ref().map(|s| s.id), Some(19));
            let ClipBackdrop::Still(still) = source.backdrop else {
                panic!("a still");
            };
            let open = b.when.as_ref().is_some_and(|c| c.holds(&|_| 1));
            // Pressed open, it shows the door shut.
            held.insert((open, still));
        }
        assert_eq!(
            held,
            BTreeSet::from([(false, ContentHash([2; 32])), (true, ContentHash([1; 32]))])
        );
        // The way to card 8, whose look the scene does not read: its sound is held over
        // the look pressed on, before the move.
        let way: Vec<&Button> = buttons.iter().filter(|b| b.id.0 % 100 == 1).collect();
        assert_eq!(way.len(), 2);
        assert!(way.iter().all(|b| b.action.go_to == Some(SceneId(8))));
    }

    #[test]
    fn a_sound_playing_on_as_a_movie_starts_is_mixed_into_it() {
        let stack = Stack {
            name: "synth".to_owned(),
            cards: BTreeMap::new(),
        };
        let mut disc = door();
        let movie = ClipSource::over_still("synth/blink", ContentHash([1; 32]), 0, 0);
        let clip = movie.clip(2000);
        let mut sources = BTreeMap::from([(clip.media.hash, movie)]);
        let with = sound(10, At::With);
        let button = &mut disc.scenes[0].buttons[1];
        button.action.clips = vec![mark(with), clip];
        let lengths = BTreeMap::from([(10, (20, 900))]);
        lower_click_sounds(&stack, &mut disc, &marks(&[with]), &lengths, &mut sources);
        let way: Vec<&Button> = disc.scenes[0]
            .buttons
            .iter()
            .filter(|b| b.id.0 % 100 == 1)
            .collect();
        // One clip, as long as the movie, the sound in it; no copies.
        let [b] = way.as_slice() else {
            panic!("one button");
        };
        let [mixed] = b.action.clips.as_slice() else {
            panic!("one clip");
        };
        assert_eq!(mixed.millis, 2000);
        assert_ne!(mixed.media.hash, clip.media.hash);
        let source = &sources[&mixed.media.hash];
        assert_eq!(source.movie.as_deref(), Some("synth/blink"));
        assert_eq!(source.mixed.iter().map(|s| s.id).collect::<Vec<_>>(), [20]);
    }

    #[test]
    fn marks_are_named_by_their_sound_and_place() {
        let a = sound(1, At::Before);
        let b = sound(1, At::After);
        assert_ne!(mark(a).media.hash, mark(b).media.hash);
        assert_eq!(marks([&a, &b])[&mark(b).media.hash], b);
    }
}
