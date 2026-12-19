//! The DVD limits the menu program must stay within, and how its navigation commands
//! are counted against them.
//!
//! See `docs/dvd-limits.md` for where each number comes from.

use crate::lower::{lower, native_menu};
use crate::nav::{Instruction, Link, NavCommand, Target};
use ld_ir::Comparison;

use crate::program::{Command, Menu, MenuRef, Test};
use crate::registers::{Gprms, Operand, ProgramRegister, Set, SetOp};

/// The authoring backend a disc is compiled for, which decides how its navigation
/// commands are laid out and so how many each program chain holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Authoring {
    /// dvdauthor, without its jumppad: jumps between titlesets go through dispatchers
    /// of the backend's own, as the native writer's do.
    Dvdauthor,
    /// The native writer (`ld_dvd::native_layout`), with a dispatcher on the program's
    /// own registers.
    Native,
}

/// The limits a compiled disc must stay within.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Limits {
    /// The most buttons on one menu.
    pub buttons_per_menu: usize,
    /// The most navigation commands (pre, post and cell together) in one program chain.
    pub commands_per_pgc: usize,
    /// The most menus of the program in the menu domain of one titleset.
    pub menus_per_titleset: usize,
    /// The most titlesets on the disc.
    pub titlesets: usize,
    /// The general parameter registers the backend keeps for itself, which the program
    /// and the game state must leave alone.
    pub reserved_gprms: Gprms,
    /// How the backend lays out navigation commands.
    pub authoring: Authoring,
    /// The most bytes of a titleset's menu VOBs, which are one file.
    pub menu_vob_bytes: u64,
}

impl Limits {
    /// The limits of a disc authored with dvdauthor, which are tighter than the
    /// DVD-Video ones in menus per titleset: dvdauthor's `jump menu N` stops at 99, and
    /// a titleset's way out to the video manager's dispatcher follows its menus. They
    /// keep `g15` ([`SPILL`]) for the buttons of more than one instruction.
    pub const DVDAUTHOR: Limits = Limits {
        buttons_per_menu: 36,
        commands_per_pgc: 128,
        menus_per_titleset: 98,
        titlesets: 99,
        reserved_gprms: Gprms::range(SPILL, SPILL),
        authoring: Authoring::Dvdauthor,
        menu_vob_bytes: MENU_VOB_BYTES,
    };

    /// The limits of the native writer. A menu domain may hold 32,767 program chains,
    /// but the menus are spread over titlesets of at most 1,024 menus each, so that
    /// each titleset's IFO stays well under libdvdread's warning at 10,000 chains while
    /// a scene's menus, which stay together, may number several hundred; 99 titlesets
    /// of 1,024 hold 101,376 menus. The writer keeps no register for itself.
    pub const NATIVE: Limits = Limits {
        buttons_per_menu: 36,
        commands_per_pgc: 128,
        menus_per_titleset: 1024,
        titlesets: 99,
        reserved_gprms: Gprms::NONE,
        authoring: Authoring::Native,
        menu_vob_bytes: MENU_VOB_BYTES,
    };
}

/// The most bytes of a titleset's menu VOBs: one file, `VTS_nn_0.VOB`, of at most
/// 1 GiB.
pub const MENU_VOB_BYTES: u64 = 1 << 30;

/// The most bytes a still menu's VOB takes: its I-frame fits the decoder's video
/// buffer (224 KiB), with room for its NAV pack, subpicture and silent sound.
pub const STILL_MENU_BYTES: u64 = 256 * 1024;

/// The bytes a clip may take per millisecond of play at most: the program stream's
/// rate, 10.08 Mbit/s, which no VOB exceeds.
pub const CLIP_BYTES_PER_MILLI: u64 = 1260;

/// Clips longer than this, in milliseconds, have a button that skips them.
pub const SKIP_AFTER_MILLIS: u32 = 10_000;

/// The most bytes a clip's VOB can take: its length at the program stream's rate, and
/// a second more for the start delay and the last VOBU's padding.
pub fn clip_bytes(clip: &ld_ir::Clip) -> u64 {
    (u64::from(clip.millis) + 1000) * CLIP_BYTES_PER_MILLI
}

/// The bytes of a sector, and so of a pack of a VOB.
const SECTOR_BYTES: u64 = 2048;

/// The bytes of sound a second, at the one bitrate of every sound on the disc.
const SOUND_BYTES_PER_SECOND: u64 = ld_media::SOUND_BITRATE as u64 / 8;

/// The fewest bytes of sound an audio pack holds, but for the last of a VOBU's: a
/// sector less the pack header (14 bytes), the PES packet's header with its timestamp
/// and buffer size (17), and the AC-3 substream's header (4), rounded down.
const AUDIO_PACK_SOUND_BYTES: u64 = 2000;

/// The shortest VOBU of sound only, in milliseconds.
const MIN_SOUND_VOBU_MILLIS: u64 = 400;

/// The most bytes a sound held under a still for `millis` milliseconds adds to the
/// still menu's VOB, in VOBUs of sound only: its AC-3 frames, a second more for the
/// encoder's delay and padding and the frames the still's own VOBU holds, in audio
/// packs, and for each VOBU (one at least every [`MIN_SOUND_VOBU_MILLIS`], and one
/// more at either end) a NAV pack and the audio pack it leaves part full. 10 s come to
/// 142 sectors, 284 KiB (the muxer writes about 210 KiB).
pub fn held_sound_bytes(millis: u32) -> u64 {
    let millis = u64::from(millis);
    let sound = (millis + 1000) * SOUND_BYTES_PER_SECOND / 1000;
    let vobus = millis / MIN_SOUND_VOBU_MILLIS + 2;
    (sound.div_ceil(AUDIO_PACK_SOUND_BYTES) + 2 * vobus) * SECTOR_BYTES
}

/// The most bytes the VOBs of `menu` can take in its titleset's menu VOBs: its clips,
/// or its still with its sound held under it, or nothing for a chain of commands only.
pub fn menu_bytes(menu: &Menu) -> u64 {
    if !menu.clips.is_empty() {
        menu.clips.iter().map(clip_bytes).sum()
    } else if menu.still.is_some() {
        STILL_MENU_BYTES + menu.sound.map_or(0, |s| held_sound_bytes(s.millis))
    } else {
        0
    }
}

/// A VOB of a clip of a chain of clips, as far as anything but the chain's own
/// commands goes: the clip, and the chain's buttons, each of which runs just the chain's
/// post commands (the button that skips the clips), so that the native writer makes
/// it link to them whatever they are ([`native_menu`]). Chains of a titleset whose
/// clips have the same `ClipVob` share one VOB for it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClipVob {
    /// The clip.
    pub clip: ld_ir::Clip,
    /// The button selected at first.
    pub default_button: u32,
    /// Each button's number, its rectangle's left, top, right and bottom, and the
    /// buttons the up, down, left and right keys select.
    pub buttons: Vec<[u32; 9]>,
}

/// The VOB of clip `n` of `menu`, if the menu is a chain of clips whose VOBs other
/// chains may share: every button of it runs just its post commands.
pub fn clip_vob(menu: &Menu, n: usize) -> Option<ClipVob> {
    let clip = *menu.clips.get(n)?;
    let shared = menu.plays_clips() && menu.buttons.iter().all(|b| b.commands() == menu.post);
    shared.then(|| ClipVob {
        clip,
        default_button: menu.default_button,
        buttons: menu
            .buttons
            .iter()
            .map(|b| {
                let r = b.rect;
                [
                    b.number, r.left, r.top, r.right, r.bottom, b.up, b.down, b.left, b.right,
                ]
            })
            .collect(),
    })
}

/// The most bytes the VOBs of `menus`, one scene's, can take in their titleset's menu
/// VOBs: each menu's ([`menu_bytes`]), but a clip that chains share
/// ([`clip_vob`]) only once.
pub fn scene_bytes(menus: &[Menu]) -> u64 {
    let mut seen = std::collections::BTreeSet::new();
    let mut bytes = 0;
    for menu in menus {
        if !menu.plays_clips() {
            bytes += menu_bytes(menu);
            continue;
        }
        for (n, clip) in menu.clips.iter().enumerate() {
            if clip_vob(menu, n).is_none_or(|vob| seen.insert(vob)) {
                bytes += clip_bytes(clip);
            }
        }
    }
    bytes
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DVDAUTHOR
    }
}

/// The register a dvdauthor button of more than one instruction sets to its number
/// before it links to its own menu, whose pre commands then run its commands
/// ([`dvdauthor_pre`]).
pub const SPILL: u8 = 15;

/// The pre commands of `menu`, menu `at`, as the dvdauthor backend writes them, and the
/// numbers of the buttons whose commands they hold. dvdauthor runs with all 16
/// registers, and then takes only buttons of one instruction. Each button whose
/// commands take more sets [`SPILL`] to its number and links to its own menu (one
/// set-and-link); the menu's pre commands start, for each such button, with a test of
/// `SPILL` for its number, under which `SPILL` is set back to 0 and the button's
/// commands run (they end with a jump). The menu's own pre commands follow.
pub fn dvdauthor_pre(menu: &Menu, at: MenuRef) -> (Vec<u32>, Vec<Command>) {
    let here = Some(at.titleset);
    let mut numbers = Vec::new();
    let mut pre = Vec::new();
    for b in &menu.buttons {
        let commands = b.commands();
        if instructions(&commands, here) <= 1 {
            continue;
        }
        numbers.push(b.number);
        let then = u16::try_from(commands.len() + 1).expect("a button has few commands");
        pre.push(Command::If {
            test: Test {
                gprm: SPILL,
                compare: Comparison::Eq,
                value: u16::try_from(b.number).expect("at most 36 buttons"),
            },
            then,
        });
        pre.push(Command::Set(Set {
            gprm: SPILL,
            op: SetOp::Mov,
            operand: Operand::Constant(0),
        }));
        pre.extend(commands);
    }
    pre.extend(menu.pre.iter().copied());
    (numbers, pre)
}

/// Stands for the instructions a jump to `to` takes, as `authoring` lays it out, in
/// a program chain of the menu domain of `titleset`, or of the first-play chain or the
/// video manager's menus when `titleset` is `None`: only their number and kind are
/// right.
///
/// A jump to a menu of the same titleset is one `LinkPGCN`. Any other jump to a menu
/// goes through the video manager, because the VM cannot jump from one titleset's menus
/// straight to another's, nor from outside a titleset to any of its menus but the
/// entry ones. Both backends set `g1` to the target and link to the titleset's way out
/// to the video manager's dispatcher in one instruction, or, from first play, set `g1`
/// and jump to the target titleset's dispatcher.
fn jump(to: MenuRef, titleset: Option<u32>) -> Vec<NavCommand> {
    let set = Set {
        gprm: ProgramRegister::Scratch.gprm(),
        op: SetOp::Mov,
        operand: Operand::Constant(0),
    };
    let jump_ss = Instruction::Jump(Target::FirstPlay).into();
    if Some(to.titleset) == titleset {
        return vec![Link::Pgc(1).into()];
    }
    match titleset {
        Some(_) => vec![
            Instruction::SetLink {
                set,
                link: Link::Pgc(1),
            }
            .into(),
        ],
        None => vec![set.into(), jump_ss],
    }
}

/// The number of VM instructions `commands` take, as both backends lay them out, in a
/// program chain of the menu domain of `titleset`, or of the first-play chain when
/// `titleset` is `None`: see [`lower`].
pub(crate) fn instructions(commands: &[Command], titleset: Option<u32>) -> usize {
    lower(commands, 1, &mut |to| jump(to, titleset)).len()
}

/// The number of navigation commands the program chain of `menu` holds once authored
/// by `authoring`, when it is menu `at`.
///
/// dvdauthor writes the selection of the default button (for a menu with buttons),
/// the pre commands of [`dvdauthor_pre`], which hold the commands of each button of
/// more than one instruction, and the post commands, or an exit if there are none.
/// The native writer's layout is [`native_menu`]'s.
pub(crate) fn menu_commands(menu: &Menu, at: MenuRef, authoring: Authoring) -> usize {
    let here = Some(at.titleset);
    match authoring {
        Authoring::Dvdauthor => {
            let count = |commands: &[Command]| instructions(commands, here);
            let (_, pre) = dvdauthor_pre(menu, at);
            usize::from(!menu.buttons.is_empty()) + count(&pre) + count(&menu.post).max(1)
        }
        Authoring::Native => native_menu(menu, &mut |to| jump(to, here)).len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::{MenuButton, MenuRef};
    use ld_ir::{ButtonId, Clip, ContentHash, MediaKind, MediaRef, SceneId};
    use ld_media::OutputRect;

    fn clip(n: u8, millis: u32) -> Clip {
        Clip {
            media: MediaRef {
                hash: ContentHash([n; 32]),
                kind: MediaKind::Clip,
            },
            millis,
        }
    }

    fn jump(menu: u32) -> Command {
        Command::JumpMenu(MenuRef { titleset: 1, menu })
    }

    /// A chain that plays `clips` and then jumps to `to`, with a button that skips
    /// them, which runs `skip`.
    fn chain(clips: Vec<Clip>, to: u32, skip: Command) -> Menu {
        Menu {
            scene: SceneId(1),
            still: None,
            default_button: 1,
            buttons: vec![MenuButton {
                number: 1,
                source: ButtonId(u32::MAX),
                rect: OutputRect {
                    left: 8,
                    top: 8,
                    right: 700,
                    bottom: 560,
                },
                up: 1,
                down: 1,
                left: 1,
                right: 1,
                before: Vec::new(),
                command: skip,
            }],
            pre: Vec::new(),
            post: vec![jump(to)],
            clips,
            sound: None,
        }
    }

    #[test]
    fn chains_that_skip_to_their_ends_share_their_clips_vobs() {
        let (long, other) = (clip(1, 20_000), clip(2, 3000));
        let a = chain(vec![long, other], 2, jump(2));
        let b = chain(vec![long], 3, jump(3));
        assert_eq!(clip_vob(&a, 0), clip_vob(&b, 0));
        assert!(clip_vob(&a, 0).is_some());
        assert_ne!(clip_vob(&a, 1), clip_vob(&a, 0));
        assert_eq!(clip_vob(&a, 2), None);
        // Each clip counts once.
        assert_eq!(
            scene_bytes(&[a.clone(), b.clone()]),
            clip_bytes(&long) + clip_bytes(&other)
        );
        // A button that does anything but what the chain's end does keeps the VOB the
        // chain's own.
        let own = chain(vec![long], 3, jump(4));
        assert_eq!(clip_vob(&own, 0), None);
        assert_eq!(
            scene_bytes(&[a, own]),
            2 * clip_bytes(&long) + clip_bytes(&other)
        );
        // A look's motion is the look's own.
        let mut motion = chain(vec![long], 3, jump(3));
        motion.still = Some(MediaRef {
            hash: ContentHash([3; 32]),
            kind: MediaKind::Still,
        });
        assert_eq!(clip_vob(&motion, 0), None);
    }

    #[test]
    fn a_still_menu_counts_the_sound_held_under_it() {
        let mut still = chain(Vec::new(), 2, jump(2));
        still.still = Some(MediaRef {
            hash: ContentHash([3; 32]),
            kind: MediaKind::Still,
        });
        assert_eq!(menu_bytes(&still), STILL_MENU_BYTES);
        still.sound = Some(ld_ir::HeldSound {
            media: MediaRef {
                hash: ContentHash([4; 32]),
                kind: MediaKind::Sound,
            },
            millis: 10_000,
        });
        // 88 packs of sound and 27 VOBUs, each with its NAV pack and a part-full pack.
        assert_eq!(held_sound_bytes(10_000), 142 * 2048);
        assert_eq!(menu_bytes(&still), STILL_MENU_BYTES + 142 * 2048);
        assert_eq!(scene_bytes(&[still.clone(), still]), 2 * (256 + 284) * 1024);
        // 1,024 such menus fit a titleset's menu VOBs, with room for clips.
        assert!(1024 * (STILL_MENU_BYTES + held_sound_bytes(10_000)) < MENU_VOB_BYTES * 6 / 10);
    }
}
