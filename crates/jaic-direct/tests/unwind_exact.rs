//! Ours: the unwind tables of `direct` objects describe the frame at every instruction. On x86-64
//! Linux a program with two returns and a call with stack arguments is linked, run under gdb one
//! instruction at a time, and at each pc the canonical frame address `.eh_frame` gives (read by
//! `llvm-dwarfdump --eh-frame`) is compared with the real one (the stack pointer at function entry
//! plus 8). On arm64 the same is checked against a model of the stack pointer over the
//! disassembly, since no arm64 debugger is installed here.
use std::path::Path;
use std::process::Command;

use jaic::ir::{BinOp, Builder, Callee, CmpOp, Conv, Program, Sig, Ty};
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, build, export_entry};

/// The path of the LLVM tool `name`, from the pinned install; a missing one fails the test with
/// what to install.
fn llvm(name: &str) -> std::path::PathBuf {
    jacket_config::llvm::tool(name).unwrap_or_else(|e| panic!("{e}"))
}

fn sig(n: usize) -> Sig {
    Sig {
        params: vec![Ty::I64; n],
        returns: vec![Ty::I64],
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

/// `callee` of eight arguments (two on the stack) with two returns, and `jaic_main` calling it
/// twice.
fn program() -> Program {
    let mut program = Program::default();
    let callee = program.reserve_func_with_sig("callee".into(), sig(8), 1);
    let main = program.reserve_func_with_sig("main_fn".into(), sig(0), 2);
    let mut b = Builder::new("callee".into(), sig(8));
    let p: Vec<_> = (0..8).map(|i| b.param(i)).collect();
    let zero = b.iconst(Ty::I64, 0);
    let is_zero = b.cmp(CmpOp::Eq, Ty::I64, p[0], zero);
    let (first, second) = (b.new_block(), b.new_block());

    b.branch(is_zero, first, second);
    b.switch_to(first);
    let sum = b.bin(BinOp::Add, Ty::I64, p[6], p[7]);

    b.ret(vec![sum]);
    b.switch_to(second);
    let sum = b.bin(BinOp::Add, Ty::I64, p[0], p[7]);

    b.ret(vec![sum]);
    program.funcs[callee.0 as usize] = Some(b.finish());

    let mut b = Builder::new("main_fn".into(), sig(0));
    let args = |b: &mut Builder, first: u64| -> Vec<_> {
        (0..8).map(|i| b.iconst(Ty::I64, first + i)).collect()
    };
    let a = args(&mut b, 1);
    let x = b.call(Callee::Func(callee), a, &[Ty::I64]).get(0);
    let a = args(&mut b, 0);
    let y = b.call(Callee::Func(callee), a, &[Ty::I64]).get(0);
    let sum = b.bin(BinOp::Add, Ty::I64, x, y);

    b.ret(vec![sum]);
    program.funcs[main.0 as usize] = Some(b.finish());
    export_entry(&mut program, main);
    program
}

fn run(tool: &str, args: &[&str]) -> String {
    let out = Command::new(tool)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{tool} is needed ({e}); apt install llvm-23 gdb clang"));
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();

    text.push_str(&String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{tool} {args:?}:\n{text}");
    text
}

/// A frame-address rule: `CFA = register + offset`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Rule {
    from: u64,
    reg: String,
    offset: i64,
}

/// The rules of each FDE of `file` from `llvm-dwarfdump --eh-frame`: (first pc, end pc, rules by
/// address).
fn fdes(file: &Path) -> Vec<(u64, u64, Vec<Rule>)> {
    let text = run(
        llvm("llvm-dwarfdump").to_str().unwrap(),
        &["--eh-frame", file.to_str().unwrap()],
    );
    let mut out: Vec<(u64, u64, Vec<Rule>)> = Vec::new();

    for line in text.lines() {
        if let Some(rest) = line.split("FDE ").nth(1).filter(|_| line.contains("pc=")) {
            let range = rest.split("pc=").nth(1).unwrap().split_whitespace().next();
            let (a, b) = range.unwrap().split_once("...").unwrap();
            let hex = |s: &str| u64::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();

            out.push((hex(a), hex(b), Vec::new()));
        } else if let Some((addr, rest)) = line.trim().split_once(": CFA=")
            && addr.starts_with("0x")
            && let Some(fde) = out.last_mut()
        {
            let rule = rest.split([':', ' ']).next().unwrap();
            let (reg, offset) = match rule.find(['+', '-']) {
                Some(i) => (&rule[..i], rule[i..].parse::<i64>().unwrap()),
                None => (rule, 0),
            };

            fde.2.push(Rule {
                from: u64::from_str_radix(addr.trim_start_matches("0x"), 16).unwrap(),
                reg: reg.to_string(),
                offset,
            });
        }
    }

    out
}

fn rule_at(rules: &[Rule], pc: u64) -> &Rule {
    rules.iter().rev().find(|r| r.from <= pc).expect("a rule")
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "runs x86-64 Linux programs: needs an x86-64 Linux host"
)]
fn x64_cfa_is_exact_at_every_instruction_of_a_run() {
    let target = Target::new(TargetOs::Linux, TargetCpu::X64);

    assert!(
        Target::host() == target,
        "this test runs natively on x86-64 Linux"
    );
    let object = build(Input::Program(program()), target, Via::Objects).unwrap();
    let dir = object.parent().unwrap();
    let driver = dir.join("driver.c");
    let exe = dir.join("exe");

    std::fs::write(
        &driver,
        "extern long long jaic_main(void);\nint main(void){return jaic_main() == 0;}\n",
    )
    .unwrap();
    run(
        "clang",
        &[
            "-no-pie",
            driver.to_str().unwrap(),
            object.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ],
    );

    // The functions' places, from the symbol table.
    let symbols = run("nm", &["-S", "--defined-only", exe.to_str().unwrap()]);
    let place = |name: &str| -> (u64, u64) {
        let line = symbols
            .lines()
            .find(|l| {
                l.split_whitespace()
                    .nth(3)
                    .is_some_and(|n| n.starts_with(name))
            })
            .unwrap_or_else(|| panic!("no symbol {name}:\n{symbols}"));
        let mut f = line.split_whitespace();
        let hex = |s: Option<&str>| u64::from_str_radix(s.unwrap(), 16).unwrap();

        (hex(f.next()), hex(f.next()))
    };
    let (main_at, main_len) = place("jaic_main");
    let (callee_at, callee_len) = place("callee");
    let script = dir.join("steps.gdb");

    std::fs::write(
        &script,
        format!(
            "set pagination off\nset confirm off\nbreak *{main_at}\nrun\nset $top = $rsp + 8\n\
             while $rsp < $top\n  printf \"S %lx %lx %lx\\n\", $pc, $rsp, $rbp\n  stepi\nend\nquit\n"
        ),
    )
    .unwrap();

    let log = run(
        "gdb",
        &[
            "--nx",
            "--batch",
            "-x",
            script.to_str().unwrap(),
            exe.to_str().unwrap(),
        ],
    );
    let all = fdes(&exe);
    let rules_of = |at: u64| {
        &all.iter()
            .find(|(a, b, _)| (*a..*b).contains(&at))
            .unwrap_or_else(|| panic!("no FDE for {at:#x}"))
            .2
    };
    // Where each function was entered: the canonical frame address of the frame it is in.
    let mut cfa: [Option<u64>; 2] = [None, None];
    let mut checked = [0usize; 2];
    let mut seen_epilogue_ret = [false; 2];

    for line in log.lines().filter(|l| l.starts_with("S ")) {
        let v: Vec<u64> = line[2..]
            .split_whitespace()
            .map(|x| u64::from_str_radix(x, 16).unwrap())
            .collect();
        let (pc, rsp, rbp) = (v[0], v[1], v[2]);
        let which = if (main_at..main_at + main_len).contains(&pc) {
            0
        } else if (callee_at..callee_at + callee_len).contains(&pc) {
            1
        } else {
            continue;
        };
        let start = [main_at, callee_at][which];

        if pc == start {
            cfa[which] = Some(rsp + 8);
        }

        let want = cfa[which].expect("a function is entered at its first instruction");
        let rule = rule_at(rules_of(pc), pc);
        let base = match rule.reg.as_str() {
            "RSP" => rsp,
            "RBP" => rbp,
            other => panic!("unexpected register {other}"),
        };

        assert_eq!(
            base.wrapping_add_signed(rule.offset),
            want,
            "at {pc:#x} (offset {}) of {}: rule {rule:?}",
            pc - start,
            ["jaic_main", "callee"][which]
        );
        checked[which] += 1;
        seen_epilogue_ret[which] |= rule.reg == "RSP";
    }

    // Both functions were walked through, and the epilogue's last instructions were reached.
    assert!(checked[0] > 20 && checked[1] > 8, "{checked:?}\n{log}");
    assert!(seen_epilogue_ret.iter().all(|&s| s), "{log}");
}

/// The instructions of each function of the arm64 object `file`: (name, [(offset, text)]).
fn disassembly(file: &Path) -> Vec<(String, Vec<(u64, String)>)> {
    let text = run(
        llvm("llvm-objdump").to_str().unwrap(),
        &["-d", "--no-show-raw-insn", file.to_str().unwrap()],
    );
    let mut out: Vec<(String, Vec<(u64, String)>)> = Vec::new();

    for line in text.lines() {
        if let Some((_, name)) = line.split_once(" <")
            && line.ends_with(">:")
        {
            out.push((name.trim_end_matches(">:").to_string(), Vec::new()));
        } else if let Some((addr, ins)) = line.trim().split_once(':')
            && let Ok(at) = u64::from_str_radix(addr.trim(), 16)
            && let Some(f) = out.last_mut()
        {
            f.1.push((at, ins.trim().replace('\t', " ")));
        }
    }

    out
}

/// The frame the model says exists before each instruction of an arm64 function: `(sp_below_cfa,
/// fp_below_cfa)`.
fn model(code: &[(u64, String)]) -> Vec<(u64, u64, Option<u64>)> {
    let (mut sp, mut fp) = (0u64, None);
    let mut out = Vec::new();

    for (at, ins) in code {
        out.push((*at, sp, fp));

        let code = ins.split("//").next().unwrap();
        let words: Vec<&str> = code.split([' ', ',']).filter(|w| !w.is_empty()).collect();
        let imm = |w: &str| {
            let n = w.trim_start_matches('#');

            n.strip_prefix("0x").map_or_else(
                || n.parse::<u64>().unwrap(),
                |h| u64::from_str_radix(h, 16).unwrap(),
            )
        };

        match words.as_slice() {
            ["stp", "x29", "x30", "[sp", pre] if pre.starts_with("#-0x10]") => sp += 16,
            ["mov", "x29", "sp"] => fp = Some(sp),
            ["sub", "sp", "sp", n] => sp += imm(n),
            ["sub", "sp", "sp", n, "lsl", "#12"] => sp += imm(n) << 12,
            ["mov", "sp", "x29"] => sp = fp.expect("a frame pointer"),
            ["ldp", "x29", "x30", "[sp]", "#0x10"] => sp -= 16,
            _ => {
                assert!(
                    !words
                        .iter()
                        .any(|w| w.trim_matches(['[', ']', '!']) == "sp")
                        || words[0] == "ldr"
                        || words[0] == "str"
                        || words[0] == "ldur"
                        || words[0] == "stur"
                        || words[0] == "ldrb"
                        || words[0] == "strb"
                        || words[0] == "add"
                        || words[0] == "adrp"
                        || ["ldp", "stp"].contains(&words[0]),
                    "the model does not know `{ins}`"
                );
            }
        }
    }

    out
}

#[test]
fn arm64_cfa_matches_a_model_of_the_stack_pointer_at_every_instruction() {
    let target = Target::new(TargetOs::Linux, TargetCpu::Arm64);
    let object = build(Input::Program(program()), target, Via::Objects).unwrap();
    let code = disassembly(&object);
    let eh = run(
        llvm("llvm-dwarfdump").to_str().unwrap(),
        &["--eh-frame", object.to_str().unwrap()],
    );
    let mut fdes: Vec<Vec<Rule>> = Vec::new();

    for line in eh.lines() {
        if line.contains(" FDE ") {
            fdes.push(Vec::new());
        } else if let Some((addr, rest)) = line.trim().split_once(": CFA=")
            && addr.starts_with("0x")
            && let Some(f) = fdes.last_mut()
        {
            let rule = rest.split([':', ' ']).next().unwrap();
            let (reg, offset) = match rule.find(['+', '-']) {
                Some(i) => (&rule[..i], rule[i..].parse::<i64>().unwrap()),
                None => (rule, 0),
            };

            f.push(Rule {
                from: u64::from_str_radix(addr.trim_start_matches("0x"), 16).unwrap(),
                reg: reg.to_string(),
                offset,
            });
        }
    }

    let functions: Vec<_> = code.iter().filter(|(_, ins)| !ins.is_empty()).collect();

    assert_eq!(functions.len(), fdes.len(), "{eh}");

    let mut checked = 0;

    for ((name, ins), rules) in functions.iter().zip(&fdes) {
        // An unrelocated FDE starts at whatever its pc field says: its first row is the function's
        // first instruction.
        let base = ins[0].0;
        let first = rules[0].from;

        for (at, sp, fp) in model(ins) {
            let rule = rule_at(rules, first + (at - base));
            let want = match rule.reg.as_str() {
                "W31" | "X31" | "SP" | "WSP" => sp,
                "W29" | "X29" => fp.expect("a frame pointer"),
                other => panic!("unexpected register {other}"),
            };

            assert_eq!(
                i128::from(want),
                i128::from(rule.offset),
                "at offset {} of {name}: rule {rule:?}",
                at - base
            );
            checked += 1;
        }
    }

    assert!(checked > 40, "{checked}");
}

#[test]
fn windows_arm64_xdata_has_an_epilogue_scope_per_return() {
    let target = Target::windows(TargetCpu::Arm64, true);
    let object = build(Input::Program(program()), target, Via::Objects).unwrap();
    let text = run(
        llvm("llvm-readobj").to_str().unwrap(),
        &["--unwind", object.to_str().unwrap()],
    );

    // `callee` returns twice; each return is a scope whose codes undo `mov sp, x29` and the pop
    // of the frame record.
    assert!(text.contains("EpilogueScopes"), "{text}");
    assert!(text.matches("EpilogueScope {").count() >= 3, "{text}");
    assert!(text.contains("; mov sp, fp"), "{text}");
    assert!(text.contains("; ldp x29, x30, [sp], #16"), "{text}");
}

/// A tool that is not part of LLVM, or a loud failure naming what to install.
fn need(tool: &str, package: &str) {
    let found = Command::new(tool)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());

    assert!(
        found,
        "`{tool}` is needed\nnote: install it (Debian: `apt install {package}`)"
    );
}

/// The same single-step check as x86-64, on arm64: natively under `gdb` on an arm64 host, else
/// under `qemu-aarch64 -g` and `gdb-multiarch`. At each pc the canonical frame address
/// `.eh_frame` gives is the stack pointer the function was entered with.
#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn arm64_cfa_is_exact_at_every_instruction_of_a_run() {
    let native = cfg!(target_arch = "aarch64");
    let debugger = if native {
        "gdb"
    } else {
        "gdb-multiarch"
    };

    need(debugger, debugger);

    if !native {
        need("qemu-aarch64", "qemu-user");
    }

    need(
        "aarch64-linux-gnu-gcc",
        "gcc-aarch64-linux-gnu libc6-dev-arm64-cross",
    );

    let target = Target::new(TargetOs::Linux, TargetCpu::Arm64);
    let object = build(Input::Program(program()), target, Via::Objects).unwrap();
    let dir = object.parent().unwrap();
    let driver = dir.join("driver.c");
    let exe = dir.join("exe");

    std::fs::write(
        &driver,
        "extern long long jaic_main(void);\nint main(void){return jaic_main() == 0;}\n",
    )
    .unwrap();
    run(
        "aarch64-linux-gnu-gcc",
        &[
            "-static",
            driver.to_str().unwrap(),
            object.to_str().unwrap(),
            "-o",
            exe.to_str().unwrap(),
        ],
    );

    let symbols = run(
        llvm("llvm-nm").to_str().unwrap(),
        &["-S", "--defined-only", exe.to_str().unwrap()],
    );
    let place = |name: &str| -> (u64, u64) {
        let line = symbols
            .lines()
            .find(|l| {
                l.split_whitespace()
                    .nth(3)
                    .is_some_and(|n| n.starts_with(name))
            })
            .unwrap_or_else(|| panic!("no symbol {name}:\n{symbols}"));
        let mut f = line.split_whitespace();
        let hex = |s: Option<&str>| u64::from_str_radix(s.unwrap(), 16).unwrap();

        (hex(f.next()), hex(f.next()))
    };
    let (main_at, main_len) = place("jaic_main");
    let (callee_at, callee_len) = place("callee");
    let mut qemu = None;
    let attach = if native {
        format!("break *{main_at}\nrun\n")
    } else {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();

        qemu = Some(
            Command::new("qemu-aarch64")
                .args(["-g", &port.to_string()])
                .arg(&exe)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .expect("qemu-aarch64 starts"),
        );

        // qemu's debug stub takes one connection, so it is not probed: give it time to listen.
        std::thread::sleep(std::time::Duration::from_secs(1));
        format!(
            "set architecture aarch64\ntarget remote 127.0.0.1:{port}\nbreak *{main_at}\ncontinue\n"
        )
    };
    let script = dir.join("steps.gdb");

    std::fs::write(
        &script,
        format!(
            "set pagination off\nset confirm off\n{attach}\
             set $back = $lr\nwhile $pc != $back\n  \
             printf \"S %lx %lx %lx\\n\", $pc, $sp, $x29\n  stepi\nend\nkill\nquit\n"
        ),
    )
    .unwrap();

    let log = run(
        debugger,
        &[
            "--nx",
            "--batch",
            "-x",
            script.to_str().unwrap(),
            exe.to_str().unwrap(),
        ],
    );

    if let Some(mut qemu) = qemu {
        let _ = qemu.kill();
        let _ = qemu.wait();
    }

    let all = fdes(&exe);
    let rules_of = |at: u64| {
        &all.iter()
            .find(|(a, b, _)| (*a..*b).contains(&at))
            .unwrap_or_else(|| panic!("no FDE for {at:#x}"))
            .2
    };
    // The stack pointer each function was entered with: its canonical frame address.
    let mut cfa: [Option<u64>; 2] = [None, None];
    let mut checked = [0usize; 2];
    let mut after_release = [false; 2];

    for line in log.lines().filter(|l| l.starts_with("S ")) {
        let v: Vec<u64> = line[2..]
            .split_whitespace()
            .map(|x| u64::from_str_radix(x, 16).unwrap())
            .collect();
        let (pc, sp, fp) = (v[0], v[1], v[2]);
        let which = if (main_at..main_at + main_len).contains(&pc) {
            0
        } else if (callee_at..callee_at + callee_len).contains(&pc) {
            1
        } else {
            continue;
        };
        let start = [main_at, callee_at][which];

        if pc == start {
            cfa[which] = Some(sp);
        }

        let want = cfa[which].expect("a function is entered at its first instruction");
        let rule = rule_at(rules_of(pc), pc);
        let base = match rule.reg.as_str() {
            "W31" | "X31" | "WSP" | "SP" => sp,
            "W29" | "X29" => fp,
            other => panic!("unexpected register {other}"),
        };

        assert_eq!(
            base.wrapping_add_signed(rule.offset),
            want,
            "at {pc:#x} (offset {}) of {}: rule {rule:?}",
            pc - start,
            ["jaic_main", "callee"][which]
        );
        checked[which] += 1;
        after_release[which] |= rule.reg.contains("31") || rule.reg.ends_with("SP");
    }

    assert!(checked[0] > 20 && checked[1] > 8, "{checked:?}\n{log}");
    assert!(after_release.iter().all(|&s| s), "{log}");
}
