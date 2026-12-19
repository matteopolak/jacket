//! Ours: the wasm structuring pass (`wasm::cfg`) on hand-built and random block graphs. A small
//! interpreter of the structured code runs it with a stream of branch decisions, and the blocks
//! it visits must be the blocks a walk of the graph with the same decisions visits.
use jaic_direct::wasm::cfg::{Ctl, Exit, Scratch, structure};

/// A stream of decisions (xorshift).
struct Choices(u64);

impl Choices {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

const STEPS: usize = 300;

/// The blocks visited by walking the graph.
fn walk(exits: &[Exit], seed: u64) -> Vec<u32> {
    let mut c = Choices(seed);
    let mut b = 0u32;
    let mut seen = Vec::new();

    while seen.len() < STEPS {
        seen.push(b);
        b = match &exits[b as usize] {
            Exit::Jump(t) => *t,
            Exit::Branch(t, e) => {
                if c.next(2) == 0 {
                    *t
                } else {
                    *e
                }
            }
            Exit::Switch(ts) => ts[c.next(ts.len())],
            Exit::Return | Exit::Unreachable => break,
        };
    }

    seen
}

/// The blocks visited by running the structured code.
fn run(code: &[Ctl], seed: u64) -> Vec<u32> {
    // The matching `Else` and `End` of every opener.
    let mut pair = vec![(usize::MAX, usize::MAX); code.len()];
    let mut open = Vec::new();

    for (i, c) in code.iter().enumerate() {
        match c {
            Ctl::Block | Ctl::Loop | Ctl::If(_) => open.push(i),
            Ctl::Else => pair[*open.last().unwrap()].0 = i,
            Ctl::End => pair[open.pop().unwrap()].1 = i,
            _ => {}
        }
    }

    assert!(open.is_empty(), "every construct is closed");

    let mut c = Choices(seed);
    let mut seen = Vec::new();
    // (opener index) of the constructs we are in.
    let mut stack: Vec<usize> = Vec::new();
    let mut pc = 0;
    let br = |stack: &mut Vec<usize>, d: u32| -> usize {
        let at = stack.len() - 1 - d as usize;
        let opener = stack[at];

        if code[opener] == Ctl::Loop {
            stack.truncate(at + 1);
            opener + 1
        } else {
            stack.truncate(at);
            pair[opener].1 + 1
        }
    };

    while seen.len() < STEPS {
        let Some(ctl) = code.get(pc) else {
            panic!("the code fell off its end");
        };

        pc = match ctl {
            Ctl::Block | Ctl::Loop => {
                stack.push(pc);
                pc + 1
            }
            Ctl::If(_) => {
                if c.next(2) == 0 {
                    stack.push(pc);
                    pc + 1
                } else if pair[pc].0 != usize::MAX {
                    stack.push(pc);
                    pair[pc].0 + 1
                } else {
                    pair[pc].1 + 1
                }
            }
            Ctl::Else => {
                let opener = stack.pop().unwrap();

                pair[opener].1 + 1
            }
            Ctl::End => {
                stack.pop();
                pc + 1
            }
            Ctl::Body(b) => {
                seen.push(*b);
                pc + 1
            }
            Ctl::Br(d) => br(&mut stack, *d),
            Ctl::Switch(_, depths) => {
                let d = depths[c.next(depths.len())];

                br(&mut stack, d)
            }
            Ctl::Return(_) | Ctl::Unreachable(_) => break,
        };
    }

    seen
}

fn check(exits: &[Exit]) -> Vec<Ctl> {
    let mut code = Vec::new();

    structure(exits, &mut Scratch::default(), &mut code).expect("a reducible graph");

    for seed in 1..40 {
        assert_eq!(
            run(&code, seed),
            walk(exits, seed),
            "seed {seed}, graph {exits:?}, code {code:?}"
        );
    }

    code
}

use Exit::{Branch, Jump, Return, Switch};

#[test]
fn a_diamond_becomes_an_if_and_a_block() {
    let code = check(&[Branch(1, 2), Jump(3), Jump(3), Return]);

    assert_eq!(
        code,
        [
            Ctl::Block,
            Ctl::Body(0),
            Ctl::If(0),
            Ctl::Body(1),
            Ctl::Br(1),
            Ctl::Else,
            Ctl::Body(2),
            Ctl::Br(1),
            Ctl::End,
            Ctl::End,
            Ctl::Body(3),
            Ctl::Return(3),
        ]
    );
}

#[test]
fn a_while_loop() {
    // 0 -> 1 (header) -> 2 (body) -> 1, 1 -> 3 (exit).
    let code = check(&[Jump(1), Branch(2, 3), Jump(1), Return]);

    assert!(code.contains(&Ctl::Loop));
}

#[test]
fn nested_loops() {
    // 1: outer header, 2: inner header, 3: inner body, 4: outer latch, 5: exit.
    check(&[
        Jump(1),
        Branch(2, 5),
        Branch(3, 4),
        Jump(2),
        Jump(1),
        Return,
    ]);
}

#[test]
fn a_break_out_of_two_loops() {
    // The inner body (3) can leave both loops straight to 6.
    check(&[
        Jump(1),
        Branch(2, 6),
        Branch(3, 5),
        Branch(6, 4),
        Jump(2),
        Jump(1),
        Return,
    ]);
}

#[test]
fn a_continue_of_the_outer_loop_from_the_inner_one() {
    check(&[
        Jump(1),
        Branch(2, 6),
        Branch(3, 5),
        Branch(1, 4),
        Jump(2),
        Jump(1),
        Return,
    ]);
}

#[test]
fn a_switch_with_cases_written_in_place_and_shared_targets() {
    // Cases 1 and 2 are only reached from the switch; 3 is reached by two cases and by 1.
    check(&[Switch(vec![1, 2, 3, 3]), Jump(3), Return, Jump(4), Return]);
}

#[test]
fn a_switch_in_a_loop_that_continues_and_breaks() {
    check(&[Jump(1), Switch(vec![2, 1, 3, 4]), Jump(1), Jump(4), Return]);
}

#[test]
fn a_branch_with_both_arms_to_one_block() {
    check(&[Branch(1, 1), Return]);
}

#[test]
fn unreachable_blocks_are_left_out() {
    let code = check(&[Return, Jump(0)]);

    assert!(!code.contains(&Ctl::Body(1)));
}

#[test]
fn a_long_chain_needs_no_deep_stack() {
    let mut exits: Vec<Exit> = (1..20_000).map(Jump).collect();

    exits.push(Return);
    check(&exits);
}

#[test]
fn an_irreducible_graph_is_refused() {
    // 0 branches into the middle of the cycle 1 <-> 2 from both sides.
    let mut code = Vec::new();
    let err = structure(
        &[Branch(1, 2), Jump(2), Jump(1)],
        &mut Scratch::default(),
        &mut code,
    )
    .unwrap_err();

    assert!(err.to_string().contains("irreducible"));
}

#[test]
fn random_reducible_graphs() {
    let mut c = Choices(0x9e37_79b9_7f4a_7c15);
    let mut tried = 0;

    while tried < 3000 {
        let n = 2 + c.next(12);
        let exits: Vec<Exit> = (0..n)
            .map(|_| {
                let t = |c: &mut Choices| c.next(n) as u32;

                match c.next(10) {
                    0 => Return,
                    1..=3 => Jump(t(&mut c)),
                    4..=7 => Branch(t(&mut c), t(&mut c)),
                    _ => {
                        let k = 1 + c.next(4);

                        Switch((0..k).map(|_| t(&mut c)).collect())
                    }
                }
            })
            .collect();
        let mut code = Vec::new();

        if structure(&exits, &mut Scratch::default(), &mut code).is_ok() {
            check(&exits);
            tried += 1;
        }
    }
}
