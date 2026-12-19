//! Lowering a list of program [`Command`]s to VM instructions ([`NavCommand`]s).
//!
//! The program's commands are backend-neutral; a backend decides how a jump to a menu
//! becomes instructions, and [`lower`] does the rest the same way for every backend,
//! as dvdauthor compiles its own command language:
//!
//! - a [`Command::Set`] is one instruction, and one immediately followed, in the same
//!   list or block, by a jump that is a single unconditional link becomes one
//!   set-and-link;
//! - a [`Command::If`] whose block is one instruction with room for a condition (a
//!   register set or a link) becomes that instruction with the test as its condition;
//!   any other block is skipped by a `goto` on the opposite test, past its end;
//! - when a `goto` leads past the last instruction, a no-op is added there for it to
//!   land on.
//!
//! [`native_menu`] lays out the commands of a whole menu for the native writer, which
//! puts every button command in the NAV pack as one instruction and moves the longer
//! ones into the menu's program chain, behind a jump table.

use ld_ir::Comparison;

use crate::nav::{Compare, Condition, Instruction, Link, NavCommand};
use crate::program::{Command, Menu, Test};
use crate::registers::{Operand, ProgramRegister, Set, SetOp};

/// How `to` compares in the VM's own terms.
pub fn compare(to: Comparison) -> Compare {
    match to {
        Comparison::Eq => Compare::Eq,
        Comparison::Ne => Compare::Ne,
        Comparison::Lt => Compare::Lt,
        Comparison::Le => Compare::Le,
        Comparison::Gt => Compare::Gt,
        Comparison::Ge => Compare::Ge,
    }
}

/// The comparison that holds exactly when `c` does not.
pub fn negate(c: Comparison) -> Comparison {
    match c {
        Comparison::Eq => Comparison::Ne,
        Comparison::Ne => Comparison::Eq,
        Comparison::Lt => Comparison::Ge,
        Comparison::Ge => Comparison::Lt,
        Comparison::Gt => Comparison::Le,
        Comparison::Le => Comparison::Gt,
    }
}

/// The condition of an instruction that runs when `test` holds.
pub fn condition(test: Test) -> Condition {
    Condition {
        gprm: test.gprm,
        compare: compare(test.compare),
        operand: Operand::Constant(test.value),
    }
}

/// Lowers `commands`, which start at line `first_line` (counted from 1) of their
/// list of instructions, lowering each jump with `jump`.
pub fn lower(
    commands: &[Command],
    first_line: usize,
    jump: &mut dyn FnMut(crate::MenuRef) -> Vec<NavCommand>,
) -> Vec<NavCommand> {
    let mut out = Vec::new();
    let mut gotos = Vec::new();
    block(commands, first_line, jump, &mut out, &mut gotos);
    let end = first_line + out.len();
    if gotos.iter().any(|&line| line >= end) {
        out.push(Instruction::Nop.into());
    }
    out
}

/// Whether `command` is a single link with no condition.
fn is_link(command: &NavCommand) -> Option<Link> {
    match (command.condition, command.instruction) {
        (None, Instruction::Link(link)) => Some(link),
        _ => None,
    }
}

/// Lowers the block `commands` onto `out`, whose first instruction is at line
/// `first_line`; records the line each `goto` leads to in `gotos`.
fn block(
    commands: &[Command],
    first_line: usize,
    jump: &mut dyn FnMut(crate::MenuRef) -> Vec<NavCommand>,
    out: &mut Vec<NavCommand>,
    gotos: &mut Vec<usize>,
) {
    let base = out.len();
    let mut i = 0;
    while i < commands.len() {
        match commands[i] {
            Command::JumpMenu(to) => {
                out.extend(jump(to));
                i += 1;
            }
            Command::Set(set) => {
                let merged = match commands.get(i + 1) {
                    Some(&Command::JumpMenu(to)) => match jump(to).as_slice() {
                        [single] => is_link(single),
                        _ => None,
                    },
                    _ => None,
                };
                match merged {
                    Some(link) => {
                        out.push(Instruction::SetLink { set, link }.into());
                        i += 2;
                    }
                    None => {
                        out.push(Instruction::Set(set).into());
                        i += 1;
                    }
                }
            }
            Command::If { test, then } => {
                let end = (i + 1 + usize::from(then)).min(commands.len());
                let body = &commands[i + 1..end];
                let line = first_line + (out.len() - base);
                let mut inner = Vec::new();
                let mut inner_gotos = Vec::new();
                block(body, line + 1, jump, &mut inner, &mut inner_gotos);
                let foldable = match inner.as_slice() {
                    [only] if only.condition.is_none() => {
                        matches!(only.instruction, Instruction::Set(_) | Instruction::Link(_))
                    }
                    _ => false,
                };
                if foldable {
                    let mut only = inner[0];
                    only.condition = Some(condition(test));
                    out.push(only);
                } else {
                    gotos.extend(inner_gotos);
                    let after = line + 1 + inner.len();
                    gotos.push(after);
                    out.push(NavCommand {
                        condition: Some(condition(Test {
                            compare: negate(test.compare),
                            ..test
                        })),
                        instruction: Instruction::Goto(u8::try_from(after).unwrap_or(u8::MAX)),
                    });
                    out.extend(inner);
                }
                i = end;
            }
        }
    }
}

/// The commands of a menu as the native writer lays them out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeMenu {
    /// The pre commands: the selection of the default button, if the menu has
    /// buttons, then the menu's own.
    pub pre: Vec<NavCommand>,
    /// The post commands: the jump table into the buttons whose commands are longer
    /// than one instruction, those commands, and then the menu's own.
    pub post: Vec<NavCommand>,
    /// The command of each button, in button order: one instruction each.
    pub buttons: Vec<NavCommand>,
}

impl NativeMenu {
    /// The number of commands of the menu's program chain.
    pub fn len(&self) -> usize {
        self.pre.len() + self.post.len()
    }

    /// Whether the program chain has no commands.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Lays out the commands of `menu` for the native writer, lowering each jump with
/// `jump`.
///
/// A button whose commands are one instruction has that instruction, but for a button of
/// a chain of clips that runs just the chain's post commands (the button that skips the
/// clips), which links to them: so every such button is the same instruction whatever
/// the chain, and the chains that play a clip can share its VOB. Any other button sets
/// `g1` ([`ProgramRegister::Scratch`]) to its number and links to the end
/// of the chain, whose post commands start with a jump table on `g1`: a `goto` to the
/// commands of each such button but the last, whose commands follow the table. Each
/// button's commands end with a `break` unless they end with a jump or a link.
pub fn native_menu(
    menu: &Menu,
    jump: &mut dyn FnMut(crate::MenuRef) -> Vec<NavCommand>,
) -> NativeMenu {
    let mut pre = Vec::new();
    if !menu.buttons.is_empty() {
        let button = u16::try_from(menu.default_button).unwrap_or(u16::MAX);
        pre.push(Instruction::SelectButton(Operand::Constant(button)).into());
    }
    let first = pre.len() + 1;
    pre.extend(lower(&menu.pre, first, jump));

    let scratch = ProgramRegister::Scratch.gprm();
    let mut buttons = Vec::new();
    let mut spilled = Vec::new();
    for b in &menu.buttons {
        let commands = b.commands();
        if menu.plays_clips() && commands == menu.post {
            buttons.push(Instruction::Link(Link::TailPgc).into());
            continue;
        }
        let lowered = lower(&commands, 1, jump);
        if let [only] = lowered.as_slice() {
            buttons.push(*only);
        } else {
            let number = u16::try_from(b.number).unwrap_or(u16::MAX);
            buttons.push(
                Instruction::SetLink {
                    set: Set {
                        gprm: scratch,
                        op: SetOp::Mov,
                        operand: Operand::Constant(number),
                    },
                    link: Link::TailPgc,
                }
                .into(),
            );
            spilled.push((number, commands));
        }
    }

    let mut post = Vec::new();
    if let Some(((_, last), rest)) = spilled.split_last() {
        // The table, then the last button's commands, then the others'.
        let table = rest.len();
        let mut bodies: Vec<Vec<NavCommand>> = Vec::new();
        let mut line = table + 1;
        for commands in std::iter::once(last).chain(rest.iter().map(|(_, c)| c)) {
            let mut body = lower(commands, line, jump);
            let ends = body.last().is_some_and(|c| {
                c.condition.is_none()
                    && matches!(
                        c.instruction,
                        Instruction::Link(_)
                            | Instruction::SetLink { .. }
                            | Instruction::Jump(_)
                            | Instruction::Exit
                    )
            });
            if !ends {
                body.push(Instruction::Break.into());
            }
            line += body.len();
            bodies.push(body);
        }
        let mut start = table + 1 + bodies[0].len();
        for ((number, _), body) in rest.iter().zip(&bodies[1..]) {
            post.push(NavCommand::when(
                scratch,
                Compare::Eq,
                Operand::Constant(*number),
                Instruction::Goto(u8::try_from(start).unwrap_or(u8::MAX)),
            ));
            start += body.len();
        }
        post.extend(bodies.into_iter().flatten());
    }
    let first = post.len() + 1;
    post.extend(lower(&menu.post, first, jump));
    NativeMenu { pre, post, buttons }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MenuRef;

    fn at(menu: u32) -> MenuRef {
        MenuRef { titleset: 1, menu }
    }

    /// Jumps within titleset 1 are links; others take three instructions, as
    /// dvdauthor's jumppad does.
    fn jump(to: MenuRef) -> Vec<NavCommand> {
        if to.titleset == 1 {
            vec![Link::Pgc(u16::try_from(to.menu).unwrap()).into()]
        } else {
            let set = |gprm| Set {
                gprm,
                op: SetOp::Mov,
                operand: Operand::Constant(0),
            };
            vec![
                Instruction::Set(set(15)).into(),
                Instruction::Set(set(14)).into(),
                Instruction::Exit.into(),
            ]
        }
    }

    fn set(gprm: u8, value: u16) -> Set {
        Set {
            gprm,
            op: SetOp::Mov,
            operand: Operand::Constant(value),
        }
    }

    fn test(gprm: u8, compare: Comparison, value: u16) -> Test {
        Test {
            gprm,
            compare,
            value,
        }
    }

    fn lowered(commands: &[Command]) -> Vec<String> {
        lower(commands, 1, &mut jump)
            .iter()
            .map(|c| c.to_string())
            .collect()
    }

    /// The forms dvdauthor 0.7.2 writes for the same commands in its own language.
    #[test]
    fn commands_lower_as_dvdauthor_compiles_them() {
        // `g5 = 1; jump menu 2;`
        assert_eq!(
            lowered(&[Command::Set(set(5, 1)), Command::JumpMenu(at(2))]),
            ["g5 Mov 1; Pgc(2)"]
        );
        // `if (g3 eq 1) g4 = 2; jump menu 1;`
        let one_set = [
            Command::If {
                test: test(3, Comparison::Eq, 1),
                then: 1,
            },
            Command::Set(set(4, 2)),
            Command::JumpMenu(at(1)),
        ];
        assert_eq!(lowered(&one_set), ["if (g3 Eq 1) g4 Mov 2", "Link(Pgc(1))"]);
        // `if (g3 lt 2) { if (g4 eq 1) jump menu 2; } jump menu 1;`
        let nested = [
            Command::If {
                test: test(3, Comparison::Lt, 2),
                then: 2,
            },
            Command::If {
                test: test(4, Comparison::Eq, 1),
                then: 1,
            },
            Command::JumpMenu(at(2)),
            Command::JumpMenu(at(1)),
        ];
        assert_eq!(
            lowered(&nested),
            [
                "if (g3 Ge 2) Goto(3)",
                "if (g4 Eq 1) Link(Pgc(2))",
                "Link(Pgc(1))"
            ]
        );
        // `if (g3 eq 1) { g4 = 2; g5 = 1; } jump menu 2;`: no set-and-link across the
        // end of a block.
        let block = [
            Command::If {
                test: test(3, Comparison::Eq, 1),
                then: 2,
            },
            Command::Set(set(4, 2)),
            Command::Set(set(5, 1)),
            Command::JumpMenu(at(2)),
        ];
        assert_eq!(
            lowered(&block),
            [
                "if (g3 Ne 1) Goto(4)",
                "g4 Mov 2",
                "g5 Mov 1",
                "Link(Pgc(2))"
            ]
        );
        // `if (g3 eq 1) { g4 = 2; jump menu 2; }` and a jump to another titleset.
        let set_link = [
            Command::If {
                test: test(3, Comparison::Eq, 1),
                then: 2,
            },
            Command::Set(set(4, 2)),
            Command::JumpMenu(at(2)),
            Command::If {
                test: test(3, Comparison::Eq, 7),
                then: 1,
            },
            Command::JumpMenu(MenuRef {
                titleset: 2,
                menu: 1,
            }),
            Command::JumpMenu(at(2)),
        ];
        assert_eq!(
            lowered(&set_link),
            [
                "if (g3 Ne 1) Goto(3)",
                "g4 Mov 2; Pgc(2)",
                "if (g3 Ne 7) Goto(7)",
                "g15 Mov 0",
                "g14 Mov 0",
                "Exit",
                "Link(Pgc(2))"
            ]
        );
        // `g4 = 1; if (g3 eq 1) { g4 = 1; g5 = 2; }`: a no-op to land on at the end.
        let at_end = [
            Command::Set(set(4, 1)),
            Command::If {
                test: test(3, Comparison::Eq, 1),
                then: 2,
            },
            Command::Set(set(4, 1)),
            Command::Set(set(5, 2)),
        ];
        assert_eq!(
            lowered(&at_end),
            [
                "g4 Mov 1",
                "if (g3 Ne 1) Goto(5)",
                "g4 Mov 1",
                "g5 Mov 2",
                "Nop"
            ]
        );
    }

    #[test]
    fn a_block_past_the_end_takes_what_is_left() {
        let short = [
            Command::If {
                test: test(3, Comparison::Gt, 1),
                then: 9,
            },
            Command::JumpMenu(at(2)),
        ];
        assert_eq!(lowered(&short), ["if (g3 Gt 1) Link(Pgc(2))"]);
    }

    #[test]
    fn a_chain_s_skip_button_links_to_its_post_commands() {
        let post = vec![Command::Set(set(5, 1)), Command::JumpMenu(at(2))];
        let button = |before: Vec<Command>, command| crate::program::MenuButton {
            number: 1,
            source: ld_ir::ButtonId(u32::MAX),
            rect: ld_media::OutputRect {
                left: 0,
                top: 0,
                right: 10,
                bottom: 10,
            },
            up: 1,
            down: 1,
            left: 1,
            right: 1,
            before,
            command,
        };
        let clip = ld_ir::Clip {
            media: ld_ir::MediaRef {
                hash: ld_ir::ContentHash([1; 32]),
                kind: ld_ir::MediaKind::Clip,
            },
            millis: 20_000,
        };
        let mut menu = Menu {
            scene: ld_ir::SceneId(1),
            still: None,
            default_button: 1,
            buttons: vec![button(
                vec![Command::Set(set(5, 1))],
                Command::JumpMenu(at(2)),
            )],
            pre: Vec::new(),
            post: post.clone(),
            clips: vec![clip],
            sound: None,
        };
        let laid = native_menu(&menu, &mut jump);
        assert_eq!(laid.buttons, [Instruction::Link(Link::TailPgc).into()]);
        // The post commands are the chain's own, with no table before them.
        assert_eq!(laid.post, lower(&post, 1, &mut jump));
        // A button that runs anything else keeps its own commands.
        menu.buttons = vec![button(Vec::new(), Command::JumpMenu(at(3)))];
        let laid = native_menu(&menu, &mut jump);
        assert_eq!(laid.buttons, [Link::Pgc(3).into()]);
    }

    #[test]
    fn lines_count_from_where_the_list_starts() {
        let block = [
            Command::If {
                test: test(3, Comparison::Le, 4),
                then: 2,
            },
            Command::Set(set(4, 2)),
            Command::Set(set(5, 1)),
            Command::JumpMenu(at(2)),
        ];
        let out = lower(&block, 3, &mut jump);
        assert_eq!(out[0].to_string(), "if (g3 Gt 4) Goto(6)");
    }
}
