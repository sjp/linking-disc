//! Every navigation command that encodes decodes back to itself.

use ld_compile::nav::{
    CallTarget, Compare, Condition, Instruction, Link, MenuKind, NavCommand, Target,
};
use ld_compile::{Operand, Set, SetOp};
use proptest::prelude::*;

fn gprm() -> impl Strategy<Value = u8> {
    // Mostly valid registers, sometimes not.
    prop_oneof![9 => 0..16u8, 1 => any::<u8>()]
}

fn operand() -> impl Strategy<Value = Operand> {
    prop_oneof![
        gprm().prop_map(Operand::Gprm),
        any::<u16>().prop_map(Operand::Constant),
    ]
}

fn menu_kind() -> impl Strategy<Value = MenuKind> {
    proptest::sample::select(MenuKind::ALL.to_vec())
}

fn target() -> impl Strategy<Value = Target> {
    prop_oneof![
        Just(Target::FirstPlay),
        menu_kind().prop_map(Target::ManagerMenu),
        any::<u16>().prop_map(Target::ManagerPgc),
        (0..101u8, 0..101u8, menu_kind()).prop_map(|(titleset, title, menu)| {
            Target::TitlesetMenu {
                titleset,
                title,
                menu,
            }
        }),
    ]
}

fn call_target() -> impl Strategy<Value = CallTarget> {
    prop_oneof![
        Just(CallTarget::FirstPlay),
        menu_kind().prop_map(CallTarget::ManagerMenu),
        any::<u16>().prop_map(CallTarget::ManagerPgc),
        menu_kind().prop_map(CallTarget::TitlesetMenu),
    ]
}

fn link() -> impl Strategy<Value = Link> {
    prop_oneof![
        any::<u16>().prop_map(Link::Pgc),
        any::<u8>().prop_map(Link::Program),
        any::<u8>().prop_map(Link::Cell),
        proptest::sample::select(vec![
            Link::TopCell,
            Link::NextCell,
            Link::PrevCell,
            Link::TopProgram,
            Link::NextProgram,
            Link::PrevProgram,
            Link::TopPgc,
            Link::NextPgc,
            Link::PrevPgc,
            Link::GoUpPgc,
            Link::TailPgc,
            Link::Resume,
        ]),
    ]
}

fn set_op() -> impl Strategy<Value = SetOp> {
    proptest::sample::select(vec![
        SetOp::Mov,
        SetOp::Swap,
        SetOp::Add,
        SetOp::Sub,
        SetOp::Mul,
        SetOp::Div,
        SetOp::Mod,
        SetOp::And,
        SetOp::Or,
        SetOp::Xor,
    ])
}

fn instruction() -> impl Strategy<Value = Instruction> {
    prop_oneof![
        Just(Instruction::Nop),
        any::<u8>().prop_map(Instruction::Goto),
        Just(Instruction::Break),
        Just(Instruction::Exit),
        link().prop_map(Instruction::Link),
        any::<u8>().prop_map(Instruction::JumpTitle),
        any::<u8>().prop_map(Instruction::JumpTitlesetTitle),
        (any::<u8>(), 0..1100u16)
            .prop_map(|(title, chapter)| Instruction::JumpTitlesetChapter { title, chapter }),
        target().prop_map(Instruction::Jump),
        (call_target(), any::<u8>()).prop_map(|(target, resume_cell)| Instruction::Call {
            target,
            resume_cell
        }),
        prop_oneof![
            (0..40u16).prop_map(Operand::Constant),
            gprm().prop_map(Operand::Gprm)
        ]
        .prop_map(Instruction::SelectButton),
        (gprm(), set_op(), operand()).prop_map(|(gprm, op, operand)| Instruction::Set(Set {
            gprm,
            op,
            operand
        })),
    ]
}

fn command() -> impl Strategy<Value = NavCommand> {
    let condition = (
        gprm(),
        proptest::sample::select(Compare::ALL.to_vec()),
        operand(),
    )
        .prop_map(|(gprm, compare, operand)| Condition {
            gprm,
            compare,
            operand,
        });
    (proptest::option::of(condition), instruction()).prop_map(|(condition, instruction)| {
        NavCommand {
            condition,
            instruction,
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn commands_that_encode_decode_to_themselves(command in command()) {
        if let Ok(bytes) = command.encode() {
            prop_assert_eq!(NavCommand::decode(bytes), Ok(command));
        }
    }

    #[test]
    fn decoded_bytes_encode_to_the_same_bytes(bytes in any::<[u8; 8]>()) {
        if let Ok(command) = NavCommand::decode(bytes) {
            prop_assert_eq!(command.encode(), Ok(bytes));
        }
    }
}
