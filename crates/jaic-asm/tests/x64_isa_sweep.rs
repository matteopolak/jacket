//! Every encoding of the `jaic-isa` table, at every size and vector length, with random
//! registers, memory operands and immediates: `encode` against `llvm-mc` assembling `text`,
//! both disassembled by `llvm-objdump`.
//! Run with `cargo test -p jaic-asm --test x64_isa_sweep -- --ignored`; the `direct` job does.
mod x64_ops;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use jaic_asm::x64::table::{Address, Insn, Operand, encode, mmx, select, text};
use jaic_isa::x64::block::{Rounds, rounds};
use jaic_isa::x64::{
    Arg, Class, Enc, Lane, Layout, Op, Sem, Space, VOp, broadcast_element, instructions, lengths,
    operands, sizes,
};
use x64_ops::llvm;

/// xorshift64*: enough randomness for operands, and the same on every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) % n
    }

    fn byte(&mut self, n: u8) -> u8 {
        u8::try_from(self.below(u64::from(n))).unwrap()
    }

    fn address(&mut self) -> Address {
        // One in eight has no base: an index and a displacement, or a displacement alone.
        let base = (self.below(8) != 0).then(|| self.byte(16));
        let index = (self.below(2) == 0).then(|| {
            let mut index = self.byte(16);

            while index == 4 {
                index = self.byte(16);
            }

            (index, 1 << self.byte(4))
        });
        let disp = [0, 64, -128, 127, 128, 4096, -70_000][usize::from(self.byte(7))];

        Address {
            base,
            index,
            disp,
            rip: false,
        }
    }
}

/// The addresses that need a special encoding: `rsp` and `r12` take a `SIB` byte, `rbp` and
/// `r13` a displacement, and no base has a form of its own.
fn special_addresses() -> Vec<Address> {
    let mut out = Vec::new();

    for base in [None, Some(4), Some(5), Some(12), Some(13)] {
        for index in [None, Some((1, 1)), Some((5, 8)), Some((13, 4))] {
            for disp in [0, 8, -129] {
                out.push(Address {
                    base,
                    index,
                    disp,
                    rip: false,
                });
            }
        }
    }

    out
}

#[test]
#[ignore = "runs llvm-mc and llvm-objdump; run with --ignored"]
fn every_special_address_disassembles_like_the_assembler_output() {
    let mut cases = Vec::new();

    for (name, size, length, registers) in [
        ("mov", 8, 16, vec![Operand::Gpr(9)]),
        ("vpaddd", 4, 32, vec![Operand::Vec(1), Operand::Vec(2)]),
        ("vpaddd", 4, 64, vec![Operand::Vec(17), Operand::Vec(2)]),
    ] {
        let instruction = jaic_isa::x64::named(name).unwrap();

        for address in special_addresses() {
            let mut operands = registers.clone();

            operands.push(Operand::Mem(address));
            let enc = select(instruction, &operands, size, length, None, false)
                .unwrap_or_else(|| panic!("no {name} {address:?}"));
            let insn = Insn {
                instruction,
                enc,
                operands: &operands,
                size,
                length,
                mask: None,
                broadcast: false,
                round: None,
            };

            cases.push(case(&insn));
        }
    }

    compare("x64_isa_addresses", &cases);
}

/// What the random operands of one case may not do.
fn operand(rng: &mut Rng, enc: &Enc, arg: Arg, memory: bool, size: u16, high: bool) -> Operand {
    let registers = match enc.space {
        // The high registers of EVEX, when this case asks for them.
        Space::Evex if high => 32,
        _ => 16,
    };
    let register = |rng: &mut Rng, class: Class| match class {
        // Byte registers 4..8 are `spl` and friends, which the encoder handles with `REX`.
        Class::Gpr => Operand::Gpr(rng.byte(16)),
        Class::Vec => Operand::Vec(rng.byte(registers)),
        Class::Mask => Operand::Mask(rng.byte(8)),
    };

    match arg {
        Arg::Reg(class, _) => register(rng, class),
        Arg::RegMem(class, ..) if !memory => register(rng, class),
        Arg::RegMem(..) | Arg::Mem(_) => Operand::Mem(rng.address()),
        Arg::Cl => Operand::Gpr(1),
        Arg::One => Operand::Imm(1),
        Arg::Vsib(..) => {
            let mut address = rng.address();

            address.index = Some((rng.byte(registers), 1 << rng.byte(4)));
            Operand::Mem(address)
        }
        Arg::Imm(bytes) => {
            let bytes = if bytes == 0 {
                size.min(4)
            } else {
                u16::from(bytes)
            };
            let value = match bytes {
                // Not 1: `llvm-mc` has a shorter form for a shift by one.
                1 => 2 + i64::try_from(rng.below(126)).unwrap(),
                2 => 1000,
                8 => 0x1234_5678_9abc_def0,
                _ => 100_000,
            };

            Operand::Imm(value)
        }
    }
}

struct Case {
    ours: Vec<u8>,
    theirs: String,
}

fn case(insn: &Insn<'_>) -> Case {
    // Keep `llvm-mc` to the encoding under test: it would shorten a `VEX` form by swapping
    // sources, and prefers `VEX` to `EVEX`.
    let prefix = match insn.enc.space {
        Space::Legacy => "",
        Space::Vex => "{vex3} ",
        Space::Evex => "{evex} ",
    };

    Case {
        ours: encode(insn),
        theirs: format!("{prefix}{}", text(insn)),
    }
}

fn cases() -> Vec<Case> {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut out = Vec::new();

    for instruction in instructions() {
        let sem = instruction.sem();

        for enc in instruction.encodings() {
            let shape = operands(sem, enc);
            let memory_forms: &[bool] = if shape.iter().any(|a| matches!(a, Arg::RegMem(..))) {
                &[false, true]
            } else {
                &[false]
            };
            let mut all_lengths = lengths(sem, enc).to_vec();

            if mmx(sem, enc) {
                all_lengths.push(8);
            }

            for &length in &all_lengths {
                for &size in sizes(sem, enc) {
                    if size == 1 && !enc.byte && sizes(sem, enc) != [1] {
                        continue;
                    }

                    for &memory in memory_forms {
                        // `lock` needs a memory destination.
                        if instruction.name.starts_with("lock_")
                            && !(matches!(shape[0], Arg::Mem(_))
                                || memory && matches!(shape[0], Arg::RegMem(..)))
                        {
                            continue;
                        }

                        for round in 0..4 {
                            let mut ops: Vec<Operand> = shape
                                .iter()
                                .map(|&a| operand(&mut rng, enc, a, memory, size, round == 3))
                                .collect();

                            fix(sem, enc, length, &mut ops);
                            let insn = Insn {
                                instruction,
                                enc,
                                operands: &ops,
                                size,
                                length,
                                mask: mask(&mut rng, sem, enc, round),
                                broadcast: false,
                                round: None,
                            };

                            picked(&mut out, sem, &insn, memory);
                            out.extend(rounded(sem, &insn, memory, round).map(|r| case(&r)));
                        }
                    }
                }
            }
        }
    }

    out
}

/// `insn` with a rounding mode, where one is written for it: an `EVEX` conversion between
/// registers, 512 bits wide or scalar. The truncating ones only suppress exceptions.
fn rounded<'a>(sem: Sem, insn: &Insn<'a>, memory: bool, mode: usize) -> Option<Insn<'a>> {
    let mode = u8::try_from(mode).unwrap();
    let allowed = match rounds(sem, insn.size)? {
        Rounds::Mode => true,
        Rounds::Suppress => mode == 0,
    };
    let scalar = lengths(sem, insn.enc) == [16];

    let taken =
        allowed && insn.enc.space == Space::Evex && !memory && (insn.length == 64 || scalar);

    taken.then_some(Insn {
        round: Some(mode),
        ..*insn
    })
}

/// The encoding under test, what `select` picks for the same operands, and that one with its
/// memory operand broadcast.
fn picked(out: &mut Vec<Case>, sem: Sem, insn: &Insn<'_>, memory: bool) {
    out.push(case(insn));

    // And what `select` picks for the same operands.
    let chosen = select(
        insn.instruction,
        insn.operands,
        insn.size,
        insn.length,
        insn.mask,
        false,
    )
    .unwrap_or_else(|| panic!("no encoding for {}", text(insn)));
    let insn = Insn {
        enc: chosen,
        ..*insn
    };

    out.push(case(&insn));

    // The memory operand as one repeated element.
    if memory && broadcast_element(sem, chosen) != 0 {
        out.push(case(&Insn {
            broadcast: true,
            ..insn
        }));
    }
}

/// A write mask for some EVEX cases: gathers and scatters always take one, and the lane-wise
/// operations are checked with one.
fn mask(rng: &mut Rng, sem: Sem, enc: &Enc, round: usize) -> Option<(u8, bool)> {
    if enc.space != Space::Evex {
        return None;
    }

    if enc.layout == Layout::Vsib {
        return Some((1 + rng.byte(7), false));
    }

    let lane_wise = matches!(
        sem,
        Sem::Vector(
            VOp::Lanes(Lane::Add | Lane::Sub | Lane::FAdd | Lane::FMul, _, false)
                | VOp::Fma(.., false)
                | VOp::Abs(_)
                | VOp::Bin(..)
        )
    );

    (lane_wise && round == 2).then(|| (1 + rng.byte(7), rng.below(2) == 0))
}

/// Constraints between operands: `lock` needs a memory destination, gathers need distinct
/// registers.
fn fix(sem: Sem, enc: &Enc, length: u16, ops: &mut [Operand]) {
    // There are eight MMX registers.
    if length == 8 {
        for o in &mut *ops {
            if let Operand::Vec(n) = o {
                *n &= 7;
            }
        }
    }

    if enc.layout == Layout::Vsib {
        let mut next = 0;
        let used = ops.iter().find_map(|o| match o {
            Operand::Mem(a) => a.index.map(|(i, _)| i),
            _ => None,
        });

        for o in &mut *ops {
            if let Operand::Vec(n) = o {
                while Some(next) == used {
                    next += 1;
                }

                *n = next;
                next += 1;
            }
        }
    }

    // `xchg` of two registers is symmetric; `llvm-mc` picks the other assignment. And
    // `xchg ax, ax` is how `nop` is written.
    if matches!(sem, Sem::Core(Op::Xchg))
        && let [Operand::Gpr(first), Operand::Gpr(second)] = ops
    {
        *first = (*first).max(1);
        *second = *first;
    }
}

fn tool(name: &str, args: &[&str], input: &str) -> String {
    use std::io::Write;
    use std::process::Stdio;

    let mut child = Command::new(llvm(name))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn an llvm tool");
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_owned();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let out = child.wait_with_output().unwrap();

    writer.join().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);

    assert!(
        out.status.success(),
        "{name} failed:\n{}",
        stderr.lines().take(90).collect::<Vec<_>>().join("\n")
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The disassembly after each `c<n>` symbol of an assembly file.
fn disassemble(dir: &Path, name: &str, asm: &str) -> BTreeMap<usize, Vec<String>> {
    let object = dir.join(format!("{name}.o"));
    let object = object.to_str().unwrap();

    tool(
        "llvm-mc",
        &[
            "-filetype=obj",
            "-triple=x86_64-unknown-linux-gnu",
            "-x86-asm-syntax=intel",
            "-o",
            object,
        ],
        asm,
    );

    let mut out = BTreeMap::new();
    let mut current = 0;
    let listing = tool(
        "llvm-objdump",
        &["-d", "--no-show-raw-insn", "--x86-asm-syntax=intel", object],
        "",
    );

    for line in listing.lines() {
        if let Some(label) = line
            .split_once("<c")
            .and_then(|(_, rest)| rest.strip_suffix(">:"))
        {
            current = label.parse().unwrap();
        } else if let Some((address, text)) = line.split_once(':')
            && !address.trim().is_empty()
            && address.trim().bytes().all(|c| c.is_ascii_hexdigit())
        {
            out.entry(current)
                .or_insert_with(Vec::new)
                .push(text.split_whitespace().collect::<Vec<_>>().join(" "));
        }
    }

    out
}

#[test]
#[ignore = "runs llvm-mc and llvm-objdump over every encoding; run with --ignored"]
fn every_encoding_disassembles_like_the_assembler_output() {
    compare("x64_isa_sweep", &cases());
}

/// Disassembles our bytes and `llvm-mc`'s for the same text.
fn compare(name: &str, cases: &[Case]) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);

    std::fs::create_dir_all(&dir).unwrap();
    let mut ours = String::new();
    let mut theirs = String::from(".intel_syntax noprefix\n");

    for (i, case) in cases.iter().enumerate() {
        use std::fmt::Write as _;

        let bytes: Vec<String> = case.ours.iter().map(u8::to_string).collect();

        writeln!(ours, "c{i}:\n.byte {}", bytes.join(",")).unwrap();
        writeln!(theirs, "c{i}:\n{}", case.theirs).unwrap();
    }

    let ours = disassemble(&dir, "ours", &ours);
    let theirs = disassemble(&dir, "theirs", &theirs);
    let mut wrong = Vec::new();
    let mut seen = std::collections::BTreeSet::new();

    for (i, case) in cases.iter().enumerate() {
        // `llvm-objdump` puts `lock` on a line of its own when it follows bytes it was given.
        let joined = |lines: Option<&Vec<String>>| lines.map(|l| l.join(" "));

        if joined(ours.get(&i)) != joined(theirs.get(&i)) {
            let name = case.theirs.split(' ').next().unwrap_or_default().to_owned();

            if seen.insert(name) {
                wrong.push(format!(
                    "{}: {:02x?} is {:?}, not {:?}",
                    case.theirs,
                    case.ours,
                    ours.get(&i),
                    theirs.get(&i)
                ));
            }
        }
    }

    assert!(
        wrong.is_empty(),
        "{} of {} cases; first per mnemonic ({}):\n{}",
        wrong.len(),
        cases.len(),
        seen.len(),
        wrong
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    println!("{} cases agree", cases.len());
}

/// One question for `llvm-mc`: does it assemble this decoration of an `EVEX` instruction?
struct Question {
    line: String,
    ours: bool,
}

/// Every `EVEX` encoding with a write mask, with zeroing and with each broadcast.
fn questions() -> Vec<Question> {
    let mut out = Vec::new();

    for instruction in instructions() {
        let sem = instruction.sem();

        for enc in instruction.encodings() {
            if enc.space != Space::Evex {
                continue;
            }

            let shape = operands(sem, enc);
            let either = shape.iter().any(|a| matches!(a, Arg::RegMem(..)));

            for &length in lengths(sem, enc) {
                for &size in sizes(sem, enc) {
                    for memory in if either {
                        &[false, true][..]
                    } else {
                        &[false][..]
                    } {
                        let mut next = 0;
                        let ops: Vec<Operand> = shape
                            .iter()
                            .map(|&arg| {
                                next += 1;
                                let address = Address {
                                    base: Some(0),
                                    index: None,
                                    disp: 0,
                                    rip: false,
                                };

                                match arg {
                                    Arg::Reg(Class::Gpr, _) => Operand::Gpr(next),
                                    Arg::Reg(Class::Vec, _) => Operand::Vec(next),
                                    Arg::Reg(Class::Mask, _) => Operand::Mask(next),
                                    Arg::RegMem(Class::Gpr, ..) if !*memory => Operand::Gpr(next),
                                    Arg::RegMem(Class::Vec, ..) if !*memory => Operand::Vec(next),
                                    Arg::RegMem(Class::Mask, ..) if !*memory => Operand::Mask(next),
                                    Arg::RegMem(..) | Arg::Mem(_) => Operand::Mem(address),
                                    Arg::Vsib(..) => Operand::Mem(Address {
                                        index: Some((9, 1)),
                                        ..address
                                    }),
                                    Arg::Imm(_) => Operand::Imm(3),
                                    Arg::Cl => Operand::Gpr(1),
                                    Arg::One => Operand::Imm(1),
                                }
                            })
                            .collect();
                        let has_memory = ops.iter().any(|o| matches!(o, Operand::Mem(_)));
                        let mut ask = |mask: Option<(u8, bool)>, broadcast: bool| {
                            let ours = select(instruction, &ops, size, length, mask, broadcast);
                            let insn = Insn {
                                instruction,
                                enc,
                                operands: &ops,
                                size,
                                length,
                                mask,
                                broadcast,
                                round: None,
                            };

                            out.push(Question {
                                line: format!("{{evex}} {}", text(&insn)),
                                ours: ours.is_some(),
                            });
                        };

                        ask(Some((1, false)), false);
                        ask(Some((1, true)), false);

                        // A gather's memory operand is never one element.
                        if has_memory && enc.layout != Layout::Vsib {
                            ask(None, true);
                        }
                    }
                }
            }
        }
    }

    out
}

#[test]
#[ignore = "asks llvm-mc about every EVEX decoration; run with --ignored"]
fn masks_and_broadcasts_are_accepted_where_llvm_mc_accepts_them() {
    use std::io::Write;
    use std::process::Stdio;

    let questions = questions();
    let mut source = String::from(".intel_syntax noprefix\n");

    for question in &questions {
        source.push_str(&question.line);
        source.push('\n');
    }

    let mut child = Command::new(llvm("llvm-mc"))
        .args([
            "-filetype=obj",
            "-triple=x86_64-unknown-linux-gnu",
            "-x86-asm-syntax=intel",
            "-o",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn llvm-mc");
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(source.as_bytes());
    });
    let out = child.wait_with_output().unwrap();

    writer.join().unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);
    // `<stdin>:12:3: error: ...`; line 1 is the syntax directive.
    let rejected: std::collections::BTreeSet<usize> = errors
        .lines()
        .filter(|l| l.contains(": error:"))
        .filter_map(|l| l.split(':').nth(1)?.parse::<usize>().ok()?.checked_sub(2))
        .collect();

    assert!(!rejected.is_empty(), "llvm-mc said nothing:\n{errors}");

    let wrong: Vec<String> = questions
        .iter()
        .enumerate()
        .filter(|(i, q)| q.ours == rejected.contains(i))
        .map(|(_, q)| {
            let verdict = if q.ours {
                "accepts"
            } else {
                "refuses"
            };
            format!("select {verdict}: {}", q.line)
        })
        .collect();

    if let Ok(path) = std::env::current_dir() {
        let _ = std::fs::write(
            path.join("../../target/evex-questions.txt"),
            wrong.join("\n"),
        );
    }

    assert!(
        wrong.is_empty(),
        "{} of {} differ:\n{}",
        wrong.len(),
        questions.len(),
        wrong
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    println!("{} decorations agree", questions.len());
}
