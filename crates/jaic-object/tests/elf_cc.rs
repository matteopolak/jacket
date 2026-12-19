//! Ours: the ELF writer and the assembler agree: the same sink calls written through
//! `AsmSink` and `clang -c` give the same sections, symbols and relocations; a hand-encoded hello
//! written by the ELF writer links with `cc` and runs.
mod elf_script;

use std::process::Command;

use elf_script::read::{Tables, read};
use elf_script::{common, dir, spec, write};
use jaic_object::text::AsmSink;
use jaic_object::{Binding, Machine, ObjectSink, RelocKind, RelocTarget, SectionKind, SymKind};

/// The target triple clang assembles `machine` for, whatever the host is.
fn triple(machine: Machine) -> &'static str {
    match machine {
        Machine::X64 => "x86_64-linux-gnu",
        _ => "aarch64-linux-gnu",
    }
}

/// What the assembler makes of the text `sink` writes.
fn assembled(
    name: &str,
    machine: Machine,
    script: impl FnOnce(&mut dyn ObjectSink<'_>),
) -> Vec<u8> {
    let (dir, _, out) = dir(name);
    let mut sink = AsmSink::new(spec(machine, false));

    script(&mut sink);
    let asm = dir.join("a.s");

    std::fs::write(&asm, sink.text()).unwrap();
    let clang = test_support::toolchain::llvm_tool("clang").unwrap_or_else(|e| panic!("{e}"));
    let result = Command::new(clang)
        .arg(format!("--target={}", triple(machine)))
        .arg("-c")
        .arg(&asm)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();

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

fn same_as_the_assembler(machine: Machine) {
    let ours = write(
        &format!("cc-ours-{machine:?}"),
        spec(machine, false),
        common,
    );
    let theirs = assembled(&format!("cc-theirs-{machine:?}"), machine, common);
    // The assembler also makes empty `.text`, `.data` and `.bss` and the stack note.
    let keep = |n: &str| !matches!(n, ".note.GNU-stack" | ".debug_line");
    let (ours, theirs): (Tables, Tables) = (read(&ours, keep), read(&theirs, keep));

    assert_eq!(ours.sections, theirs.sections);
    assert_eq!(ours.symbols, theirs.symbols);
    assert_eq!(ours.relocs, theirs.relocs);
}

#[test]
fn x64_matches_the_system_assembler() {
    same_as_the_assembler(Machine::X64);
}

#[test]
fn a64_matches_the_system_assembler() {
    same_as_the_assembler(Machine::A64);
}

/// `main` calls `greet` (same section, resolved in place), which prints through `puts`.
///
/// ```text
/// main:  sub rsp,8 ; call greet ; xor eax,eax ; add rsp,8 ; ret
/// greet: lea rdi,[rip+msg] ; jmp puts
/// ```
fn hello(s: &mut dyn ObjectSink<'_>) {
    let text = s.section(SectionKind::Text, 16);
    let ro = s.section(SectionKind::ReadOnly, 1);
    let main = s.symbol("main", Binding::Global, SymKind::Func);
    let puts = s.symbol("puts", Binding::Global, SymKind::Func);
    let greet = s.local_symbols(1, SymKind::Func, Box::new(|_, out| out.push_str("greet.1")));
    let msg = s.local_symbols(1, SymKind::Data, Box::new(|_, out| out.push_str("msg.1")));
    let at = s.append(ro, b"hello from jaic\0", 1);

    s.define(msg, ro, at, 16);

    // sub rsp,8 ; call rel32 ; xor eax,eax ; add rsp,8 ; ret
    let code = [
        0x48, 0x83, 0xec, 0x08, 0xe8, 0, 0, 0, 0, 0x31, 0xc0, 0x48, 0x83, 0xc4, 0x08, 0xc3,
    ];
    let at = s.append(text, &code, 16);

    s.define(main, text, at, code.len() as u64);
    s.reloc(
        text,
        at + 5,
        RelocKind::X64Plt32,
        RelocTarget::Sym(greet),
        -4,
    );

    // lea rdi,[rip+rel32] ; jmp rel32
    let code = [0x48, 0x8d, 0x3d, 0, 0, 0, 0, 0xe9, 0, 0, 0, 0];
    let at = s.append(text, &code, 16);

    s.define(greet, text, at, code.len() as u64);
    s.reloc(text, at + 3, RelocKind::X64Pc32, RelocTarget::Sym(msg), -4);
    s.reloc(
        text,
        at + 8,
        RelocKind::X64Plt32,
        RelocTarget::Sym(puts),
        -4,
    );
}

/// Writes the hello object; returns its directory, path and relocation count.
fn written_hello(
    name: &str,
    function_sections: bool,
) -> (std::path::PathBuf, std::path::PathBuf, usize) {
    let (dir, _, out) = dir(name);
    let scratch = dir.join("scratch");
    let mut sink = jaic_object::create(spec(Machine::X64, function_sections), &scratch).unwrap();

    hello(&mut *sink);
    sink.finish(&out).unwrap();
    let relocs = read(&std::fs::read(&out).unwrap(), |_| true).relocs;

    (dir, out, relocs.values().map(Vec::len).sum())
}

fn link_and_run(name: &str, function_sections: bool) -> usize {
    let (dir, out, relocs) = written_hello(name, function_sections);
    let exe = dir.join("hello");
    let link = Command::new("cc")
        .arg(&out)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("`cc` is needed (apt install gcc)");

    assert!(
        link.status.success(),
        "{}",
        String::from_utf8_lossy(&link.stderr)
    );
    assert!(
        link.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&link.stderr)
    );
    let run = Command::new(&exe).output().unwrap();

    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "hello from jaic\n");
    std::fs::remove_dir_all(&dir).unwrap();
    relocs
}

#[test]
fn the_hello_object_keeps_the_relocations_it_cannot_resolve() {
    // `greet.1` is resolved in place: only `msg` and `puts` stay relocations; with a section per
    // function the call to it is a relocation too.
    for (name, function_sections, count) in [("hello-obj", false, 2), ("hello-obj-fs", true, 3)] {
        let (dir, _, relocs) = written_hello(name, function_sections);

        assert_eq!(relocs, count);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "links with the system `cc` and runs the program: needs a Linux x64 host"
)]
fn a_hand_encoded_hello_links_and_runs() {
    // `greet.1` is resolved in place: only `msg` and `puts` stay relocations.
    assert_eq!(link_and_run("hello", false), 2);
}

#[test]
#[cfg_attr(
    not(all(target_os = "linux", target_arch = "x86_64")),
    ignore = "links with the system `cc` and runs the program: needs a Linux x64 host"
)]
fn a_hello_with_function_sections_links_and_runs() {
    // Every function is its own section, so the call to `greet.1` is a relocation too.
    assert_eq!(link_and_run("hello-fs", true), 3);
}
