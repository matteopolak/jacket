//! Ours: the random sweep. Random calls of every method that needs no relocation or label are
//! made on `Asm` and on `Text`; the text is assembled by `llvm-mc`, and both byte streams are
//! disassembled by `llvm-objdump` and compared instruction by instruction.
//! Run with `cargo test -p jaic-asm --test x64_sweep -- --ignored`.
mod x64_ops;

use std::path::Path;
use std::process::Command;

use jaic_asm::x64::{Asm, Text};
use jaic_asm::{Code, Product};
use jaic_object::SymId;
use x64_ops::{llvm, run};

const CASES: usize = 10_000;

/// xorshift64*: enough randomness for operands, and the same on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 11) as usize % n
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    fn reg(&mut self) -> String {
        format!("r{}", self.below(16))
    }

    fn xmm(&mut self) -> String {
        format!("x{}", self.below(16))
    }

    /// A memory operand on registers (no `rip`: that needs a relocation).
    fn mem(&mut self) -> String {
        let base = self.below(16);
        let disp = match self.below(6) {
            0 => 0,
            1 => self.below(256) as i64 - 128,
            2 => [127, 128, -128, -129][self.below(4)],
            3 => i64::from(self.next() as i32),
            _ => self.below(4096) as i64 - 2048,
        };

        if self.below(3) == 0 {
            let mut index = self.below(16);

            while index == 4 {
                index = self.below(16);
            }

            let scale = [1, 2, 4, 8][self.below(4)];

            format!("[r{base}+r{index}*{scale}:{disp}]")
        } else {
            format!("[r{base}:{disp}]")
        }
    }

    /// An immediate that fits `size` (`B8` and `B4`: 32 bits).
    fn imm(&mut self, size: &str) -> i64 {
        let (lo, hi): (i64, i64) = match size {
            "B1" => (-128, 255),
            "B2" => (-32768, 32767),
            _ => (i64::from(i32::MIN), i64::from(i32::MAX)),
        };
        let edges = [
            0, 1, -1, 127, 128, -128, -129, 255, 256, 32767, -32768, lo, hi,
        ];

        if self.below(3) == 0 {
            let e = edges[self.below(edges.len())];

            e.clamp(lo, hi)
        } else {
            lo + (self.next() % (hi - lo + 1) as u64) as i64
        }
    }
}

const SIZES: &[&str] = &["B1", "B2", "B4", "B8"];
const WIDE: &[&str] = &["B2", "B4", "B8"];
const ALU: &[&str] = &["Add", "Or", "Adc", "Sbb", "And", "Sub", "Xor", "Cmp"];
const LOCKABLE: &[&str] = &["Add", "Or", "Adc", "Sbb", "And", "Sub", "Xor"];
const SHIFT: &[&str] = &["Rol", "Ror", "Shl", "Shr", "Sar"];

const COND: &[&str] = &[
    "O", "No", "B", "Ae", "E", "Ne", "Be", "A", "S", "Ns", "P", "Np", "L", "Ge", "Le", "G",
];

const PREC: &[&str] = &["F32", "F64"];

const SHA: &[&str] = &[
    "Sha1Nexte",
    "Sha1Msg1",
    "Sha1Msg2",
    "Sha256Rnds2",
    "Sha256Msg1",
    "Sha256Msg2",
    "Sha1Rnds4:0",
    "Sha1Rnds4:1",
    "Sha1Rnds4:2",
    "Sha1Rnds4:3",
];

const PACKED: &[&str] = &[
    "Movdqa",
    "Paddb",
    "Paddw",
    "Paddd",
    "Paddq",
    "Psubb",
    "Psubw",
    "Psubd",
    "Psubq",
    "Pmullw",
    "Pmuludq",
    "Pand",
    "Pandn",
    "Por",
    "Pxor",
    "Pcmpeqb",
    "Pcmpeqw",
    "Pcmpeqd",
    "Pcmpgtb",
    "Pcmpgtw",
    "Pcmpgtd",
    "Pminub",
    "Pmaxub",
    "Pminsw",
    "Pmaxsw",
    "Punpcklbw",
    "Punpcklwd",
    "Punpckldq",
    "Punpcklqdq",
    "Punpckhbw",
    "Packuswb",
    "Addps",
    "Addpd",
    "Subps",
    "Subpd",
    "Mulps",
    "Mulpd",
    "Minps",
    "Minpd",
    "Maxps",
    "Maxpd",
];

/// Operand kinds of a method, as a signature: `S` size, `W` size of two bytes or more, `D` size
/// of four or eight, `r` general register, `x` xmm register, `m` memory, `i` immediate for the
/// last size, `A` alu operation, `L` lockable alu operation, `H` shift, `C` condition, `P`
/// precision, `c` shift count, `O` sha operation, `K` packed operation, `I` packed operation with
/// an immediate, `u` that immediate, `T` packed shift.
const METHODS: &[(&str, &str)] = &[
    ("mov_rr", "S r r"),
    ("mov_rm", "S r m"),
    ("mov_mr", "S m r"),
    ("mov_mi", "S m i"),
    ("lea", "r m"),
    ("alu_rr", "A S r r"),
    ("alu_ri", "A S r i"),
    ("alu_rm", "A S r m"),
    ("alu_mr", "A S m r"),
    ("alu_mi", "A S m i"),
    ("test_rr", "S r r"),
    ("test_ri", "S r i"),
    ("imul_rr", "W r r"),
    ("imul_rri", "W r r i"),
    ("mul_r", "S r"),
    ("imul_r", "S r"),
    ("div_r", "S r"),
    ("idiv_r", "S r"),
    ("sign_extend_acc", "S"),
    ("neg_r", "S r"),
    ("not_r", "S r"),
    ("shift_ri", "H S r c"),
    ("shift_cl", "H S r"),
    ("bswap", "D r"),
    ("bsf", "W r r"),
    ("bsr", "W r r"),
    ("setcc", "C r"),
    ("cmovcc", "C W r r"),
    ("jmp_r", "r"),
    ("jmp_m", "m"),
    ("call_r", "r"),
    ("call_m", "m"),
    ("ret", ""),
    ("push", "r"),
    ("pop", "r"),
    ("ud2", ""),
    ("int3", ""),
    ("fmov_rr", "P x x"),
    ("fmov_rm", "P x m"),
    ("fmov_mr", "P m x"),
    ("fcmp", "P x x"),
    ("fbits_to_gpr", "P r x"),
    ("fbits_from_gpr", "P x r"),
    ("cvt_int_to_f", "D P x r"),
    ("cvt_f_to_int_trunc", "P D r x"),
    ("cvt_f_to_f", "P x x"),
    ("fxor", "P x x"),
    ("fand_m", "P x m"),
    ("fxor_m", "P x m"),
    ("movdqu_rm", "x m"),
    ("movdqu_mr", "m x"),
    ("pmovmskb", "r x"),
    ("packed", "K x x"),
    ("packed_imm", "I x x u"),
    ("packed_shift", "T x c"),
    ("lock_cmpxchg", "S m r"),
    ("xchg_mr", "S m r"),
    ("lock_xadd", "S m r"),
    ("lock_alu_mr", "L S m r"),
    ("rep_movsb", ""),
    ("rep_stosb", ""),
    ("pause", ""),
    ("cpuid", ""),
    ("xgetbv", ""),
    ("rdtsc", ""),
    ("rdtscp", ""),
    ("rdrand", "W r"),
    ("rdseed", "W r"),
    ("syscall", ""),
    ("sha", "O x x"),
];

/// A random call: one of `METHODS`, a few methods of other shapes, with random operands.
fn call(rng: &mut Rng) -> String {
    let special = rng.below(METHODS.len() + 8);

    match special.checked_sub(METHODS.len()) {
        Some(0) => {
            let size = rng.pick(SIZES);
            let (reg, imm) = (rng.reg(), rng.next() as i64 >> rng.below(64));
            let imm = match size {
                "B1" => imm & 0xff,
                "B2" => imm & 0xffff,
                "B4" => imm & 0xffff_ffff,
                _ => imm,
            };

            format!("mov_ri({size}, {reg}, {imm})")
        }
        Some(1) => {
            let (from, to) = [
                ("B1", "B2"),
                ("B1", "B4"),
                ("B1", "B8"),
                ("B2", "B4"),
                ("B2", "B8"),
                ("B4", "B8"),
            ][rng.below(6)];

            if rng.below(2) == 0 {
                format!("movsx_rr({from}, {to}, {}, {})", rng.reg(), rng.reg())
            } else {
                format!("movsx_rm({from}, {to}, {}, {})", rng.reg(), rng.mem())
            }
        }
        Some(2) => {
            let from = rng.pick(&["B1", "B2", "B4"]);

            if rng.below(2) == 0 {
                format!("movzx_rr({from}, {}, {})", rng.reg(), rng.reg())
            } else {
                format!("movzx_rm({from}, {}, {})", rng.reg(), rng.mem())
            }
        }
        Some(3) => format!(
            "farith({}, {}, {}, {})",
            rng.pick(&["Add", "Sub", "Mul", "Div", "Sqrt"]),
            rng.pick(PREC),
            rng.xmm(),
            rng.xmm()
        ),
        Some(4) => format!("nop({})", 1 + rng.below(30)),
        Some(5) => format!("sub_rsp_patchable({})", rng.next() as u32 & 0x7fff_ffff),
        Some(6) => format!("fence({})", rng.pick(&["Load", "Store", "Full"])),
        Some(_) => format!(
            "prefetch({}, {})",
            rng.pick(&["T0", "T1", "T2", "Nta"]),
            rng.mem()
        ),
        None => {
            let (name, sig) = METHODS[special];
            let mut size = "B4";
            let mut args = Vec::new();

            for token in sig.split_whitespace() {
                args.push(match token {
                    "S" => {
                        size = rng.pick(SIZES);
                        size.to_string()
                    }
                    "W" => {
                        size = rng.pick(WIDE);
                        size.to_string()
                    }
                    "D" => {
                        size = rng.pick(&["B4", "B8"]);
                        size.to_string()
                    }
                    "r" => rng.reg(),
                    "x" => rng.xmm(),
                    "m" => rng.mem(),
                    "i" => rng.imm(size).to_string(),
                    "A" => rng.pick(ALU).to_string(),
                    "L" => rng.pick(LOCKABLE).to_string(),
                    "H" => rng.pick(SHIFT).to_string(),
                    "C" => rng.pick(COND).to_string(),
                    "P" => rng.pick(PREC).to_string(),
                    "c" => [1, 2, 3, 7, 31, 63, 64, 255][rng.below(8)].to_string(),
                    "O" => rng.pick(SHA).to_string(),
                    "K" => rng.pick(PACKED).to_string(),
                    "I" => {
                        size = rng.pick(&["Pshufd", "Cmpps", "Cmppd"]);
                        size.to_string()
                    }
                    "u" => {
                        let limit = if size == "Pshufd" {
                            256
                        } else {
                            8
                        };

                        rng.below(limit).to_string()
                    }
                    "T" => rng.pick(&["Psllw", "Psrlw", "Psllq", "Psrlq"]).to_string(),
                    _ => unreachable!(),
                });
            }

            format!("{name}({})", args.join(", "))
        }
    }
}

fn tool(name: &str, args: &[&str], input: Option<&str>) -> String {
    use std::io::Write;
    use std::process::Stdio;

    let mut cmd = Command::new(llvm(name));

    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().expect("spawn an llvm tool");
    let mut stdin = child.stdin.take().unwrap();
    let input = input.unwrap_or_default().to_string();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let out = child.wait_with_output().unwrap();

    writer.join().unwrap();
    assert!(
        out.status.success(),
        "{name} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// The instructions of an assembly file, as `llvm-objdump` disassembles the object.
fn disassemble(dir: &Path, name: &str, asm: &str) -> Vec<String> {
    let obj = dir.join(format!("{name}.o"));
    let obj = obj.to_str().unwrap();

    tool(
        "llvm-mc",
        &[
            "-filetype=obj",
            "-triple=x86_64-unknown-linux-gnu",
            "-o",
            obj,
        ],
        Some(asm),
    );

    tool("llvm-objdump", &["-d", "--no-show-raw-insn", obj], None)
        .lines()
        .filter_map(|l| {
            let (addr, text) = l.split_once(':')?;

            // Instruction lines start with an address; the headers do not.
            (!addr.trim().is_empty() && addr.trim().chars().all(|c| c.is_ascii_hexdigit()))
                .then(|| text.split_whitespace().collect::<Vec<_>>().join(" "))
        })
        .collect()
}

#[test]
#[ignore = "runs llvm-mc and llvm-objdump over 10,000 random calls; run with --ignored"]
fn ten_thousand_random_calls_disassemble_like_the_assembler_output() {
    let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("x64_sweep");

    std::fs::create_dir_all(&dir).unwrap();

    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let names = |s: SymId, out: &mut String| out.push_str(&format!("sym{}", s.0));
    let mut calls = Vec::new();
    let mut bytes = String::new();
    let mut text = String::new();

    for _ in 0..CASES {
        let c = call(&mut rng);
        let mut a = Asm::new();
        let mut t = Text::new(&names, 0);

        run(&mut a, &c);
        run(&mut t, &c);

        let Product::Bytes {
            bytes: b, ..
        } = a.product()
        else {
            unreachable!()
        };
        let Product::Text(s) = t.product() else {
            unreachable!()
        };

        bytes.push_str(&format!(
            "\t.byte {}\n",
            b.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        ));
        text.push_str(s);
        calls.push(c);
    }

    let ours = disassemble(&dir, "ours", &bytes);
    let theirs = disassemble(&dir, "theirs", &text);
    let mut bad = Vec::new();
    let mut line = 0;

    for c in &calls {
        // A `nop` of more than fifteen bytes is several instructions.
        let n = c.strip_prefix("nop(").map_or(1, |n| {
            n.trim_end_matches(')')
                .parse::<usize>()
                .unwrap()
                .div_ceil(15)
        });

        if ours.get(line..line + n) != theirs.get(line..line + n) {
            bad.push(format!(
                "{c}: ours {:?}, assembler {:?}",
                ours.get(line..line + n),
                theirs.get(line..line + n)
            ));
        }

        line += n;
    }

    assert!(
        ours.len() >= CASES,
        "only {} instructions were disassembled",
        ours.len()
    );
    assert_eq!(ours.len(), theirs.len(), "instruction counts differ");
    assert!(
        bad.is_empty(),
        "{} calls differ:\n{}",
        bad.len(),
        bad[..bad.len().min(30)].join("\n")
    );
}
