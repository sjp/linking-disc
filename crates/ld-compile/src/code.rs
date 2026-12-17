//! The commands that test and change the game state: conditions as compare-and-skip
//! blocks, and effects as register arithmetic on the variables' fields.

use ld_ir::{AtEnd, Comparison, Condition, Disc, Effect, VariableId};

use crate::program::{Command, CompileError, Test};
use crate::registers::{Allocation, Field, Operand, ProgramRegister, Set, SetOp};

/// The scratch register.
const SCRATCH: u8 = ProgramRegister::Scratch.gprm();

/// The most values a variable stepped by `add` or `subtract` may have: the step is
/// worked out in a register, where the value and the amount must add up to no more
/// than `0xffff`.
pub const MAX_STEPPED_VALUES: u16 = 1 << 15;

fn sets(list: Vec<Set>) -> impl Iterator<Item = Command> {
    list.into_iter().map(Command::Set)
}

fn set(gprm: u8, op: SetOp, value: u16) -> Command {
    Command::Set(Set {
        gprm,
        op,
        operand: Operand::Constant(value),
    })
}

/// A block of `body` run only if `test` holds.
fn when(test: Test, body: &[Command]) -> Vec<Command> {
    let mut out = vec![Command::If {
        test,
        then: u16::try_from(body.len()).unwrap_or(u16::MAX),
    }];
    out.extend_from_slice(body);
    out
}

/// One comparison of a condition in negation normal form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leaf {
    /// The variable compared with a constant.
    Compare(Comparison, u16),
    /// Some bit of the mask set in the variable (or, negated, none).
    AnyBits { mask: u16, negated: bool },
}

/// A condition with every `not` pushed down to the comparisons.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Nnf {
    Leaf(VariableId, Leaf),
    And(Vec<Nnf>),
    Or(Vec<Nnf>),
}

fn nnf(condition: &Condition, negated: bool) -> Nnf {
    match condition {
        Condition::Compare {
            variable,
            op,
            value,
        } => {
            let op = if negated {
                crate::lower::negate(*op)
            } else {
                *op
            };
            Nnf::Leaf(*variable, Leaf::Compare(op, *value))
        }
        Condition::AnyBits { variable, mask } => Nnf::Leaf(
            *variable,
            Leaf::AnyBits {
                mask: *mask,
                negated,
            },
        ),
        Condition::And(list) | Condition::Or(list) => {
            let list = list.iter().map(|c| nnf(c, negated)).collect();
            if matches!(condition, Condition::And(_)) != negated {
                Nnf::And(list)
            } else {
                Nnf::Or(list)
            }
        }
        Condition::Not(c) => nnf(c, !negated),
    }
}

/// Writes the commands of the game state for one disc.
#[derive(Clone, Copy)]
pub struct Code<'a> {
    pub disc: &'a Disc,
    pub allocation: &'a Allocation,
}

impl Code<'_> {
    fn field(&self, variable: VariableId) -> Field {
        *self
            .allocation
            .field(variable)
            .expect("the allocation has every variable of a valid disc")
    }

    fn values(&self, variable: VariableId) -> u16 {
        self.disc
            .variable(variable)
            .expect("a valid disc has every variable it names")
            .values
    }

    /// The commands that run `body` only if `condition` holds and otherwise go on
    /// after it. `body` must never go on after its end (it ends in a jump on every
    /// path), and be one command if the condition has an `or`: each alternative runs
    /// it. `long` moves a longer body somewhere it can jump to, returning the jump.
    pub fn when(
        &self,
        condition: &Condition,
        body: Vec<Command>,
        long: &mut dyn FnMut(Vec<Command>) -> Result<Command, CompileError>,
    ) -> Result<Vec<Command>, CompileError> {
        self.when_nnf(&nnf(condition, false), body, false, long)
    }

    /// As [`when`](Self::when), for a body that goes on after its end where
    /// `body_goes_on`: the tests of the later terms of an `and`, which go on when one
    /// fails. Such a body cannot be moved, as there is no coming back from where it
    /// goes, so an `or` repeats it after each alternative; it only tests, so running
    /// it again when a later alternative also holds changes nothing.
    fn when_nnf(
        &self,
        condition: &Nnf,
        body: Vec<Command>,
        body_goes_on: bool,
        long: &mut dyn FnMut(Vec<Command>) -> Result<Command, CompileError>,
    ) -> Result<Vec<Command>, CompileError> {
        Ok(match condition {
            Nnf::Leaf(variable, leaf) => self.leaf(*variable, *leaf, &body),
            Nnf::And(list) => {
                let mut code = body;
                let mut goes_on = body_goes_on;
                for c in list.iter().rev() {
                    code = self.when_nnf(c, code, goes_on, long)?;
                    goes_on = true;
                }
                code
            }
            Nnf::Or(list) => {
                let body = if body.len() > 1 && !body_goes_on {
                    vec![long(body)?]
                } else {
                    body
                };
                let mut code = Vec::new();
                for c in list {
                    code.extend(self.when_nnf(c, body.clone(), body_goes_on, long)?);
                }
                code
            }
        })
    }

    /// `body` run only if the comparison `leaf` of `variable` holds.
    fn leaf(&self, variable: VariableId, leaf: Leaf, body: &[Command]) -> Vec<Command> {
        let f = self.field(variable);
        match leaf {
            Leaf::Compare(compare, value) => {
                let value = value << f.offset;
                if f.alone {
                    // The register holds the field's bits and nothing else.
                    when(
                        Test {
                            gprm: f.gprm,
                            compare,
                            value,
                        },
                        body,
                    )
                } else {
                    let mut out: Vec<Command> = sets(f.isolate(SCRATCH)).collect();
                    out.extend(when(
                        Test {
                            gprm: SCRATCH,
                            compare,
                            value,
                        },
                        body,
                    ));
                    out
                }
            }
            Leaf::AnyBits { mask, negated } => {
                let mut out = vec![
                    Command::Set(Set {
                        gprm: SCRATCH,
                        op: SetOp::Mov,
                        operand: Operand::Gprm(f.gprm),
                    }),
                    set(SCRATCH, SetOp::And, mask << f.offset),
                ];
                let compare = if negated {
                    Comparison::Eq
                } else {
                    Comparison::Ne
                };
                out.extend(when(
                    Test {
                        gprm: SCRATCH,
                        compare,
                        value: 0,
                    },
                    body,
                ));
                out
            }
        }
    }

    /// The commands that apply `effects` in order.
    pub fn effects(&self, effects: &[Effect]) -> Result<Vec<Command>, CompileError> {
        let mut out = Vec::new();
        for effect in effects {
            out.extend(self.effect(effect)?);
        }
        Ok(out)
    }

    fn effect(&self, effect: &Effect) -> Result<Vec<Command>, CompileError> {
        let variable = effect.variable();
        let f = self.field(variable);
        let n = self.values(variable);
        let step = |add: bool, amount: u16, at_end: AtEnd| -> Result<Vec<Command>, CompileError> {
            if n > MAX_STEPPED_VALUES {
                return Err(CompileError::SteppedTooWide {
                    variable,
                    values: n,
                    max: MAX_STEPPED_VALUES,
                });
            }
            // The value is in the scratch register, from 0 to n - 1, so neither
            // n + amount nor 2n - amount passes 0xffff.
            let mut out: Vec<Command> = sets(f.read(SCRATCH)).collect();
            let test = |compare, value| Test {
                gprm: SCRATCH,
                compare,
                value,
            };
            match (add, at_end) {
                (true, AtEnd::Wrap) | (false, AtEnd::Wrap) => {
                    let by = if add { amount } else { n - amount };
                    out.push(set(SCRATCH, SetOp::Add, by));
                    out.extend(when(
                        test(Comparison::Ge, n),
                        &[set(SCRATCH, SetOp::Sub, n)],
                    ));
                }
                (true, AtEnd::Clamp) => {
                    out.push(set(SCRATCH, SetOp::Add, amount));
                    out.extend(when(
                        test(Comparison::Gt, n - 1),
                        &[set(SCRATCH, SetOp::Mov, n - 1)],
                    ));
                }
                (false, AtEnd::Clamp) => {
                    out.extend(when(
                        test(Comparison::Lt, amount),
                        &[set(SCRATCH, SetOp::Mov, amount)],
                    ));
                    out.push(set(SCRATCH, SetOp::Sub, amount));
                }
            }
            out.extend(sets(f.write(SCRATCH)));
            Ok(out)
        };
        match *effect {
            Effect::Set { value, .. } => Ok(sets(f.set(value)).collect()),
            Effect::Toggle { .. } => Ok(sets(f.toggle()).collect()),
            Effect::FlipBits { mask, .. } => Ok(sets(f.flip(mask)).collect()),
            Effect::Add { amount, at_end, .. } => step(true, amount, at_end),
            Effect::Subtract { amount, at_end, .. } => step(false, amount, at_end),
        }
    }

    /// The commands that give `variable` its initial value.
    pub fn reset(&self, variable: VariableId) -> Vec<Command> {
        let initial = self
            .disc
            .variable(variable)
            .expect("a valid disc has every variable it names")
            .initial;
        sets(self.field(variable).set(initial)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registers::GPRMS;
    use ld_ir::{Life, Variable};

    /// Runs `commands` on `gprms` as the VM does, ignoring jumps.
    fn run(commands: &[Command], gprms: &mut [u16; GPRMS as usize]) {
        let mut i = 0;
        while i < commands.len() {
            match commands[i] {
                Command::Set(s) => s.apply(gprms),
                Command::If { test, then } => {
                    if !test.holds(gprms) {
                        i += usize::from(then);
                    }
                }
                Command::JumpMenu(_) => {}
            }
            i += 1;
        }
    }

    /// Whether `condition`, compiled, runs its body.
    fn taken(code: &Code, condition: &Condition, gprms: &[u16; GPRMS as usize]) -> bool {
        let marker = set(2, SetOp::Mov, 1);
        let mut long = |_: Vec<Command>| -> Result<Command, CompileError> {
            unreachable!("the body is one command")
        };
        let commands = code.when(condition, vec![marker], &mut long).unwrap();
        let mut g = *gprms;
        g[2] = 0;
        run(&commands, &mut g);
        g[2] == 1
    }

    fn disc(variables: Vec<Variable>) -> Disc {
        Disc {
            scenes: Vec::new(),
            entry: ld_ir::SceneId(0),
            variables,
            checkpoints: None,
            pages: None,
            opening: Vec::new(),
        }
    }

    fn variable(id: u32, values: u16) -> Variable {
        Variable {
            id: VariableId(id),
            values,
            initial: 0,
            life: Life::Game,
        }
    }

    /// Three variables sharing g3 (a, b) and alone in g4 (c), with the fields' values
    /// written into the registers.
    fn setting() -> (Disc, Allocation) {
        let d = disc(vec![variable(0, 6), variable(1, 16), variable(2, 9)]);
        let field = |gprm, offset, width, alone| Field {
            gprm,
            offset,
            width,
            exclusive: false,
            alone,
        };
        let allocation = Allocation {
            reserved: crate::Gprms::NONE,
            game: crate::Gprms::range(3, 15),
            fields: [
                (VariableId(0), field(3, 0, 3, false)),
                (VariableId(1), field(3, 3, 4, false)),
                (VariableId(2), field(4, 2, 4, true)),
            ]
            .into(),
            initial: [0; 16],
        };
        (d, allocation)
    }

    fn registers(a: &Allocation, values: [u16; 3]) -> [u16; 16] {
        let mut g = [0xbeef; 16];
        g[3] = 0;
        g[4] = 0;
        for (id, value) in (0..3).zip(values) {
            let f = a.fields[&VariableId(id)];
            g[usize::from(f.gprm)] |= value << f.offset;
        }
        g
    }

    #[test]
    fn every_condition_form_tests_what_the_ir_says() {
        let (d, a) = setting();
        let code = Code {
            disc: &d,
            allocation: &a,
        };
        let cmp = |id, op, value| Condition::Compare {
            variable: VariableId(id),
            op,
            value,
        };
        let ops = [
            Comparison::Eq,
            Comparison::Ne,
            Comparison::Lt,
            Comparison::Le,
            Comparison::Gt,
            Comparison::Ge,
        ];
        let mut conditions = Vec::new();
        for id in 0..3 {
            for op in ops {
                conditions.push(cmp(id, op, 3));
            }
            conditions.push(Condition::AnyBits {
                variable: VariableId(id),
                mask: 0b101,
            });
        }
        conditions.push(Condition::And(vec![
            cmp(0, Comparison::Gt, 1),
            cmp(2, Comparison::Le, 4),
        ]));
        conditions.push(Condition::Or(vec![
            cmp(0, Comparison::Eq, 1),
            Condition::AnyBits {
                variable: VariableId(1),
                mask: 0b1000,
            },
        ]));
        conditions.push(Condition::Not(Box::new(Condition::Or(vec![
            cmp(1, Comparison::Lt, 7),
            Condition::And(vec![
                cmp(2, Comparison::Ne, 0),
                Condition::Not(Box::new(Condition::AnyBits {
                    variable: VariableId(0),
                    mask: 0b11,
                })),
            ]),
        ]))));
        for x in 0..6 {
            for y in 0..16 {
                for z in 0..9 {
                    let values = [x, y, z];
                    let g = registers(&a, values);
                    let state = |v: VariableId| values[v.0 as usize];
                    for c in &conditions {
                        assert_eq!(taken(&code, c, &g), c.holds(&state), "{c:?} at {values:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn an_or_runs_a_long_body_from_one_place() {
        let (d, a) = setting();
        let code = Code {
            disc: &d,
            allocation: &a,
        };
        let either = Condition::Or(vec![
            Condition::equals(VariableId(0), 1),
            Condition::equals(VariableId(2), 1),
        ]);
        let mut moved = Vec::new();
        let mut long = |body: Vec<Command>| -> Result<Command, CompileError> {
            moved.push(body);
            Ok(set(2, SetOp::Mov, 7))
        };
        let body = vec![set(5, SetOp::Mov, 1), set(6, SetOp::Mov, 1)];
        let commands = code.when(&either, body.clone(), &mut long).unwrap();
        assert_eq!(moved, [body]);
        let jumps = commands
            .iter()
            .filter(|&&c| c == set(2, SetOp::Mov, 7))
            .count();
        assert_eq!(jumps, 2);
    }

    #[test]
    fn an_and_of_ors_tests_every_term() {
        let (d, a) = setting();
        let code = Code {
            disc: &d,
            allocation: &a,
        };
        let either = |id, x, y| {
            Condition::Or(vec![
                Condition::equals(VariableId(id), x),
                Condition::equals(VariableId(id), y),
            ])
        };
        let both = Condition::And(vec![
            Condition::equals(VariableId(2), 0),
            either(0, 1, 4),
            either(1, 2, 5),
        ]);
        // The body jumps; the moved body is marked by setting g2 to 1.
        let jump = Command::JumpMenu(crate::MenuRef {
            titleset: 1,
            menu: 1,
        });
        let mut long = |body: Vec<Command>| -> Result<Command, CompileError> {
            assert_eq!(body, [set(2, SetOp::Mov, 1), jump]);
            Ok(set(2, SetOp::Mov, 1))
        };
        let commands = code
            .when(&both, vec![set(2, SetOp::Mov, 1), jump], &mut long)
            .unwrap();
        for x in 0..6 {
            for y in 0..16 {
                for z in 0..3 {
                    let values = [x, y, z];
                    let mut g = registers(&a, values);
                    g[2] = 0;
                    run(&commands, &mut g);
                    let state = |v: VariableId| values[v.0 as usize];
                    assert_eq!(g[2] == 1, both.holds(&state), "{values:?}");
                }
            }
        }
    }

    #[test]
    fn every_effect_form_changes_what_the_ir_says() {
        let (d, a) = setting();
        let code = Code {
            disc: &d,
            allocation: &a,
        };
        for id in 0..3 {
            let v = VariableId(id);
            let n = d.variables[id as usize].values;
            let mut effects = vec![Effect::Set {
                variable: v,
                value: n - 1,
            }];
            for amount in 1..n {
                for at_end in [AtEnd::Wrap, AtEnd::Clamp] {
                    effects.push(Effect::Add {
                        variable: v,
                        amount,
                        at_end,
                    });
                    effects.push(Effect::Subtract {
                        variable: v,
                        amount,
                        at_end,
                    });
                }
            }
            for effect in effects {
                let commands = code.effect(&effect).unwrap();
                for current in 0..n {
                    let mut values = [1, 2, 3];
                    values[id as usize] = current;
                    let mut g = registers(&a, values);
                    run(&commands, &mut g);
                    let mut expected = values;
                    expected[id as usize] = effect.apply(current, n);
                    let mut want = registers(&a, expected);
                    want[1] = g[1];
                    assert_eq!(g, want, "{effect:?} from {current}");
                }
            }
        }
    }

    #[test]
    fn toggles_and_resets() {
        let d = disc(vec![Variable {
            initial: 1,
            ..variable(0, 2)
        }]);
        let a = crate::allocate(&d, &crate::Limits::NATIVE).unwrap();
        let code = Code {
            disc: &d,
            allocation: &a,
        };
        let mut g = [0; 16];
        run(&code.reset(VariableId(0)), &mut g);
        assert_eq!(a.fields[&VariableId(0)].value(&g), 1);
        run(
            &code
                .effects(&[Effect::Toggle {
                    variable: VariableId(0),
                }])
                .unwrap(),
            &mut g,
        );
        assert_eq!(a.fields[&VariableId(0)].value(&g), 0);
    }

    #[test]
    fn a_step_over_too_many_values_is_an_error() {
        let d = disc(vec![variable(0, MAX_STEPPED_VALUES + 1)]);
        let a = crate::allocate(&d, &crate::Limits::NATIVE).unwrap();
        let code = Code {
            disc: &d,
            allocation: &a,
        };
        let step = Effect::Add {
            variable: VariableId(0),
            amount: 1,
            at_end: AtEnd::Wrap,
        };
        assert!(matches!(
            code.effects(&[step]),
            Err(CompileError::SteppedTooWide { .. })
        ));
        let d = disc(vec![variable(0, MAX_STEPPED_VALUES)]);
        let a = crate::allocate(&d, &crate::Limits::NATIVE).unwrap();
        let code = Code {
            disc: &d,
            allocation: &a,
        };
        let commands = code.effects(&[step]).unwrap();
        let mut g = [0; 16];
        g[usize::from(a.fields[&VariableId(0)].gprm)] = MAX_STEPPED_VALUES - 1;
        run(&commands, &mut g);
        assert_eq!(a.fields[&VariableId(0)].value(&g), 0);
    }
}
