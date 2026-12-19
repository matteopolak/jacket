//! Ours: the COFF writer and clang's assembler agree: the same sink calls written through
//! `AsmSink` and `clang --target=<triple>-pc-windows-msvc -c` give the same sections, symbols and
//! relocations; a hand-encoded program written by the COFF writer links with `lld-link` for both
//! machines and the linked code has the addresses the relocations asked for.
#![allow(
    clippy::disallowed_methods,
    reason = "the objects under test are little-endian x86-64 and arm64 COFF"
)]

mod coff_script;

use std::path::Path;
use std::process::Command;

use coff_script::read::{Tables, read};
use coff_script::{common, dir, spec, write};
use jaic_object::text::AsmSink;
use jaic_object::{Binding, Machine, ObjectSink, RelocKind, RelocTarget, SectionKind, SymKind};

/// The LLVM tool `name` as `jaic` finds it; a missing one fails the test with what to install.
fn llvm_tool(name: &str) -> std::path::PathBuf {
    test_support::toolchain::llvm_tool(name).unwrap_or_else(|e| panic!("{e}"))
}

fn triple(machine: Machine) -> &'static str {
    match machine {
        Machine::X64 => "x86_64-pc-windows-msvc",
        _ => "aarch64-pc-windows-msvc",
    }
}

/// Runs an LLVM tool, failing with its message and the install command.
fn llvm(tool: &str, args: &[&Path]) -> String {
    let out = Command::new(llvm_tool(tool))
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{tool} is needed ({e}); apt install clang-23 lld-23 llvm-23"));

    assert!(
        out.status.success(),
        "{tool}: {}{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// What clang makes of the text `script` writes through `AsmSink`.
fn assembled(
    name: &str,
    machine: Machine,
    script: impl FnOnce(&mut dyn ObjectSink<'_>),
) -> Vec<u8> {
    let (dir, _, out) = dir(name);
    let mut sink = AsmSink::new(spec(machine));

    script(&mut sink);
    let asm = dir.join("a.s");

    std::fs::write(&asm, sink.text()).unwrap();
    let result = Command::new(llvm_tool("clang"))
        .args(["-c", "-x", "assembler", "-target", triple(machine), "-o"])
        .arg(&out)
        .arg(&asm)
        .output()
        .unwrap_or_else(|e| panic!("clang is needed ({e}); apt install clang-23"));

    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stderr),
        sink.text()
    );
    let bytes = std::fs::read(&out).unwrap();

    std::fs::remove_dir_all(&dir).unwrap();
    bytes
}

/// A section: name, characteristics, size, bytes and relocations (offset, target name, type).
type SectionSummary = (String, u32, u32, Vec<u8>, Vec<(u32, String, u16)>);

/// The comparable part of an object: sections with their bytes and relocations (targets by
/// name), and the symbols that are not the assembler's own (`.file`, `@feat.00`, section
/// symbols); the assembler script has no `.def`, so the symbol type is not compared.
#[derive(Debug, PartialEq)]
struct Summary {
    sections: Vec<SectionSummary>,
    symbols: Vec<(String, u32, String, u8)>,
}

fn summary(t: &Tables) -> Summary {
    let section_name = |n: i16| match n {
        0 => String::new(),
        -1 => "ABS".into(),
        n => t.sections[n as usize - 1].name.clone(),
    };
    let mut sections: Vec<_> = t
        .sections
        .iter()
        .filter(|s| s.size > 0 || !s.relocs.is_empty())
        .map(|s| {
            (
                s.name.clone(),
                s.characteristics,
                s.size,
                s.data.clone(),
                s.relocs
                    .iter()
                    .map(|r| (r.0, t.name_at(r.1).to_string(), r.2))
                    .collect(),
            )
        })
        .collect();
    let mut symbols: Vec<_> = t
        .symbols
        .iter()
        .filter(|s| {
            s.class != 103
                && s.name != "@feat.00"
                && !t.sections.iter().any(|sec| sec.name == s.name)
        })
        .map(|s| (s.name.clone(), s.value, section_name(s.section), s.class))
        .collect();

    sections.sort();
    symbols.sort();
    Summary {
        sections,
        symbols,
    }
}

fn same_as_clang(machine: Machine) {
    let ours = write(&format!("cc-ours-{machine:?}"), spec(machine), common);
    let theirs = assembled(&format!("cc-theirs-{machine:?}"), machine, common);
    let (ours, theirs) = (summary(&read(&ours)), summary(&read(&theirs)));

    assert_eq!(ours.sections, theirs.sections);
    assert_eq!(ours.symbols, theirs.symbols);
}

#[test]
fn x64_matches_clang() {
    same_as_clang(Machine::X64);
}

#[test]
fn a64_matches_clang() {
    same_as_clang(Machine::A64);
}

/// A program of three functions and a string, hand-encoded for `machine`:
///
/// ```text
/// main:  prologue ; call greet ; call other ; address of msg ; epilogue ; ret
/// greet: ret                    (local, called from `main`: resolved in place)
/// other: ret                    (global: a relocation the linker resolves)
/// ```
///
/// with `.pdata` and `.xdata` from the unwind writer (which names its `.xdata` through local
/// symbols) and a `.drectve`.
fn program(machine: Machine, s: &mut dyn ObjectSink<'_>) {
    let text = s.section(SectionKind::Text, 16);
    let ro = s.section(SectionKind::ReadOnly, 1);
    let main = s.symbol("main", Binding::Global, SymKind::Func);
    let other = s.symbol("other", Binding::Global, SymKind::Func);
    let greet = s.local_symbols(1, SymKind::Func, Box::new(|_, out| out.push_str("greet.1")));
    let msg = s.local_symbols(1, SymKind::Data, Box::new(|_, out| out.push_str("msg.1")));
    let at = s.append(ro, b"hello from jaic\0", 1);

    s.define(msg, ro, at, 16);

    let (code, ret): (Vec<u8>, &[u8]) = match machine {
        // sub rsp,40 ; call greet ; call other ; lea rax,[rip+msg] ; add rsp,40 ; ret
        Machine::X64 => (
            vec![
                0x48, 0x83, 0xec, 0x28, 0xe8, 0, 0, 0, 0, 0xe8, 0, 0, 0, 0, 0x48, 0x8d, 0x05, 0, 0,
                0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3,
            ],
            &[0xc3],
        ),
        // sub sp,sp,#16 ; bl greet ; bl other ; adrp x0,msg ; add x0,x0,msg ; add sp,sp,#16 ; ret
        _ => (
            [
                0xd100_43ffu32,
                0x9400_0000,
                0x9400_0000,
                0x9000_0000,
                0x9100_0000,
                0x9100_43ff,
                0xd65f_03c0,
            ]
            .iter()
            .flat_map(|w| w.to_le_bytes())
            .collect(),
            &[0xc0, 0x03, 0x5f, 0xd6],
        ),
    };
    let at = s.append(text, &code, 16);

    s.define(main, text, at, code.len() as u64);

    if machine == Machine::X64 {
        s.reloc(
            text,
            at + 5,
            RelocKind::X64Plt32,
            RelocTarget::Sym(greet),
            -4,
        );
        s.reloc(
            text,
            at + 10,
            RelocKind::X64Plt32,
            RelocTarget::Sym(other),
            -4,
        );
        s.reloc(text, at + 17, RelocKind::X64Pc32, RelocTarget::Sym(msg), -4);
    } else {
        s.reloc(
            text,
            at + 4,
            RelocKind::A64Call26,
            RelocTarget::Sym(greet),
            0,
        );
        s.reloc(
            text,
            at + 8,
            RelocKind::A64Call26,
            RelocTarget::Sym(other),
            0,
        );
        s.reloc(
            text,
            at + 12,
            RelocKind::A64Page21,
            RelocTarget::Sym(msg),
            0,
        );
        s.reloc(
            text,
            at + 16,
            RelocKind::A64PageOff12 {
                scale: 1,
            },
            RelocTarget::Sym(msg),
            0,
        );
    }

    let mut unwind = jaic_object::unwind_writer(s.spec()).unwrap().unwrap();
    let frame = |func, len| jaic_object::FrameDesc {
        func,
        code_len: len,
        after_push: 0,
        after_set_fp: 0,
        prologue_len: 0,
        frame_size: 0,
        saved: Vec::new(),
        frameless: true,
        epilogues: Vec::new(),
    };

    unwind.function(&frame(main, code.len() as u32));

    for sym in [greet, other] {
        let at = s.append(text, ret, 16);

        s.define(sym, text, at, ret.len() as u64);
        unwind.function(&frame(sym, ret.len() as u32));
    }

    unwind.finish(s).unwrap();
    let d = s.section(SectionKind::Directives, 1);

    s.append(d, b" /ENTRY:main /SUBSYSTEM:CONSOLE", 1);
}

/// Links the program with `lld-link` and returns its disassembly.
fn link_and_disassemble(machine: Machine) -> String {
    let (dir, scratch, obj) = dir(&format!("link-{machine:?}"));
    let mut sink = jaic_object::create(spec(machine), &scratch).unwrap();

    program(machine, &mut *sink);
    sink.finish(&obj).unwrap();
    let exe = dir.join("hello.exe");
    let target = if machine == Machine::X64 {
        "/machine:x64"
    } else {
        "/machine:arm64"
    };
    let link = Command::new(llvm_tool("lld-link"))
        .arg(&obj)
        .arg(format!("/out:{}", exe.display()))
        .args([target, "/nodefaultlib", "/debug:symtab", "/nologo"])
        .args(if machine == Machine::X64 {
            &["/fixed"][..]
        } else {
            &[]
        })
        .output()
        .unwrap_or_else(|e| panic!("lld-link is needed ({e}); apt install lld-23"));

    assert!(
        link.status.success() && link.stderr.is_empty(),
        "{}{}",
        String::from_utf8_lossy(&link.stdout),
        String::from_utf8_lossy(&link.stderr)
    );
    let text = llvm("llvm-objdump", &[Path::new("-d"), Path::new("-s"), &exe]);

    std::fs::remove_dir_all(&dir).unwrap();
    text
}

/// The address of the first byte of `.rdata`, where the string is.
fn rdata_start(text: &str) -> String {
    let mut lines = text
        .lines()
        .skip_while(|l| *l != "Contents of section .rdata:");

    lines.next();
    lines
        .next()
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

/// The address the disassembly says `name` is at.
fn address_of(text: &str, name: &str) -> String {
    let line = text
        .lines()
        .find(|l| l.ends_with(&format!("<{name}>:")))
        .unwrap_or_else(|| panic!("no {name} in\n{text}"));

    line.split_whitespace()
        .next()
        .unwrap()
        .trim_start_matches('0')
        .to_string()
}

#[test]
fn x64_program_links_with_lld_link() {
    let text = link_and_disassemble(Machine::X64);

    // The call to `greet.1` was resolved by the writer, the call to `other` and the address of
    // the string by the linker; the linked `.pdata` holds image-relative addresses.
    for (call, target) in [("callq", "greet.1"), ("callq", "other"), ("leaq", "msg.1")] {
        let at = if target == "msg.1" {
            rdata_start(&text)
        } else {
            address_of(&text, target)
        };
        let want = format!("0x{at} <{target}>");

        assert!(
            text.lines().any(|l| l.contains(call) && l.contains(&want)),
            "{call} {target}\n{text}"
        );
    }

    assert!(text.contains("Contents of section .pdata:"), "{text}");
}

#[test]
fn a64_program_links_with_lld_link() {
    let text = link_and_disassemble(Machine::A64);

    for target in ["greet.1", "other"] {
        let want = format!("0x{} <{target}>", address_of(&text, target));

        assert!(
            text.lines()
                .any(|l| l.contains("\tbl\t") && l.contains(&want)),
            "bl {target}\n{text}"
        );
    }

    // `adrp` and `add` together are the address of the string.
    let page = text
        .lines()
        .find(|l| l.contains("adrp"))
        .and_then(|l| l.split("0x").nth(1))
        .and_then(|l| l.split_whitespace().next())
        .unwrap()
        .to_string();
    let low = text
        .lines()
        .find(|l| l.contains("\tadd\tx0, x0, #"))
        .and_then(|l| l.split("#0x").nth(1))
        .unwrap()
        .trim()
        .to_string();
    let msg = rdata_start(&text);

    assert_eq!(
        u64::from_str_radix(&page, 16).unwrap() + u64::from_str_radix(&low, 16).unwrap(),
        u64::from_str_radix(&msg, 16).unwrap(),
        "{text}"
    );
}

#[path = "unwind_support/mod.rs"]
mod unwind_support;

/// `llvm-readobj --unwind` of `bytes` without the lines that name where the unwind info is (our
/// writer points at its local symbols, the assembler at the section).
fn unwind_text(name: &str, bytes: &[u8]) -> String {
    let (dir, ..) = dir(name);
    let path = dir.join("x.obj");

    std::fs::write(&path, bytes).unwrap();
    let text = llvm("llvm-readobj", &[Path::new("--unwind"), &path]);

    std::fs::remove_dir_all(&dir).unwrap();
    text.lines()
        .filter(|l| {
            !l.contains("ExceptionRecord")
                && !l.contains("UnwindInfoAddress")
                && !l.contains("File:")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn unwind_tables_decode_like_the_assemblers() {
    use jaic_object::{Format, FrameDesc};

    for machine in [Machine::X64, Machine::A64] {
        let frames: Vec<FrameDesc> = [0u32, 16, 128, 4096, 1_000_000]
            .iter()
            .map(|&size| unwind_support::framed(machine, size, &[]))
            .chain([unwind_support::frameless()])
            .collect();
        let text =
            unwind_support::build(&unwind_support::spec(Format::Coff, machine), &frames).unwrap();
        let theirs_dir = unwind_support::dir("coff-cc");
        let theirs = unwind_support::assemble(&theirs_dir, triple(machine), &text);
        let theirs = std::fs::read(theirs).unwrap();
        let ours = write(&format!("unwind-cc-{machine:?}"), spec(machine), |s| {
            let text = s.section(SectionKind::Text, 16);
            let mut writer = jaic_object::unwind_writer(s.spec()).unwrap().unwrap();

            for (i, frame) in frames.iter().enumerate() {
                let sym = s.symbol(&format!("f{i}"), Binding::Global, SymKind::Func);
                let nop: &[u8] = if machine == Machine::X64 {
                    &[0x90]
                } else {
                    &[0x1f, 0x20, 0x03, 0xd5]
                };
                let code: Vec<u8> = nop
                    .iter()
                    .copied()
                    .cycle()
                    .take(frame.code_len as usize)
                    .collect();
                let at = s.append(text, &code, 16);

                s.define(sym, text, at, u64::from(frame.code_len));
                writer.function(&FrameDesc {
                    func: sym,
                    ..frame.clone()
                });
            }

            writer.finish(s).unwrap();
        });
        let want = unwind_text("unwind-theirs", &theirs);

        assert!(want.contains("RuntimeFunction"), "{want}");
        assert_eq!(unwind_text("unwind-ours", &ours), want);
        std::fs::remove_dir_all(&theirs_dir).unwrap();
    }
}

/// Linking on Windows: the program of `program` with the system linker, run, exits with 42.
/// Needs a Windows host: `cargo nextest run -p jaic-object coff_links --run-ignored all`.
#[test]
#[ignore = "needs a Windows host: cargo nextest run -p jaic-object coff_links --run-ignored all"]
fn coff_links() {
    let on_windows = cfg!(windows);

    assert!(
        on_windows,
        "coff_links links and runs an executable: run it on Windows (x86-64 or arm64)"
    );

    let machine = if cfg!(target_arch = "aarch64") {
        Machine::A64
    } else {
        Machine::X64
    };
    let (dir, scratch, obj) = dir("windows-links");
    let mut sink = jaic_object::create(spec(machine), &scratch).unwrap();
    let text = sink.section(SectionKind::Text, 16);
    let main = sink.symbol("main", Binding::Global, SymKind::Func);
    let other = sink.symbol("other", Binding::Global, SymKind::Func);
    // main: call other ; ret.  other: mov eax,42 ; ret.
    let (code, callee): (Vec<u8>, Vec<u8>) = if machine == Machine::X64 {
        (
            vec![
                0x48, 0x83, 0xec, 0x28, 0xe8, 0, 0, 0, 0, 0x48, 0x83, 0xc4, 0x28, 0xc3,
            ],
            vec![0xb8, 42, 0, 0, 0, 0xc3],
        )
    } else {
        (
            [0xa9bf_7bfdu32, 0x9400_0000, 0xa8c1_7bfd, 0xd65f_03c0]
                .iter()
                .flat_map(|w| w.to_le_bytes())
                .collect(),
            [0x5280_0540u32, 0xd65f_03c0]
                .iter()
                .flat_map(|w| w.to_le_bytes())
                .collect(),
        )
    };
    let at = sink.append(text, &code, 16);

    sink.define(main, text, at, code.len() as u64);

    if machine == Machine::X64 {
        sink.reloc(
            text,
            at + 5,
            RelocKind::X64Plt32,
            RelocTarget::Sym(other),
            -4,
        );
    } else {
        sink.reloc(
            text,
            at + 4,
            RelocKind::A64Call26,
            RelocTarget::Sym(other),
            0,
        );
    }

    let at = sink.append(text, &callee, 16);

    sink.define(other, text, at, callee.len() as u64);
    sink.finish(&obj).unwrap();
    let exe = dir.join("hello.exe");
    let linked = ["lld-link", "link"].iter().find_map(|tool| {
        Command::new(tool)
            .arg(&obj)
            .arg(format!("/out:{}", exe.display()))
            .args([
                "/entry:main",
                "/subsystem:console",
                "/nodefaultlib",
                "/nologo",
            ])
            .output()
            .ok()
            .filter(|o| o.status.success())
    });

    assert!(
        linked.is_some(),
        "no linker worked: install LLVM (lld-link) or the MSVC tools"
    );
    let run = Command::new(&exe).status().unwrap();

    assert_eq!(run.code(), Some(42));
    std::fs::remove_dir_all(&dir).unwrap();
}
