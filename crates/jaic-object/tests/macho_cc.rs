//! Ours: the Mach-O writer and clang's assembler agree: the same sink calls written through
//! `AsmSink` and `clang --target=<triple> -c` give the same sections, symbols and relocation
//! entries, byte for byte.
mod macho_script;

use std::process::Command;

use jaic_object::Machine;
use jaic_object::text::AsmSink;
use macho_script::read::{Tables, read};
use macho_script::{common, dir, llvm_tool, spec, triple, write};

/// What clang makes of the text the sink writes.
fn assembled(name: &str, machine: Machine) -> Vec<u8> {
    let (dir, _, out) = dir(name);
    let mut sink = AsmSink::new(spec(machine, None));

    common(&mut sink, machine, true);
    let asm = dir.join("a.s");

    // The text sink writes `.weak`, which is ELF's; Mach-O's is `.weak_definition`.
    let text: String = sink
        .text()
        .lines()
        .map(|l| match l.strip_prefix(".weak ") {
            Some(name) => format!(".globl {name}\n.weak_definition {name}\n"),
            None => format!("{l}\n"),
        })
        .collect();

    std::fs::write(&asm, &text).unwrap();
    let result = Command::new(llvm_tool("clang"))
        .arg(format!("--target={}", triple(machine)))
        .arg("-c")
        .arg(&asm)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap_or_else(|e| panic!("clang is needed ({e}); apt install clang-23"));

    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stderr),
        text
    );
    let bytes = std::fs::read(&out).unwrap();

    std::fs::remove_dir_all(&dir).unwrap();
    bytes
}

/// The zero-fill `__DATA,__bss` is a regular section of zeros in the assembler's output, because
/// the text sink writes `.zero`; everything else of it must agree.
const BSS: &str = "__DATA,__bss";

fn same_as_the_assembler(machine: Machine) {
    let ours = write(
        &format!("cc-ours-{machine:?}"),
        spec(machine, Some((11, 0))),
        |s| common(s, machine, false),
    );
    let theirs = assembled(&format!("cc-theirs-{machine:?}"), machine);
    let (ours, theirs): (Tables, Tables) = (read(&ours, |_| true), read(&theirs, |_| true));

    // Their file has the assembler's own build version, which the spec above also asks for.
    assert_eq!(ours.header, theirs.header);
    assert_eq!(ours.order, theirs.order);

    for (name, o) in &ours.sections {
        let t = &theirs.sections[name];

        if name == BSS {
            assert_eq!(o.flags & 0xff, 1, "zero-fill");
            assert!(o.bytes.is_empty());
            assert_eq!((o.addr, o.size, o.align), (t.addr, t.size, t.align));
        } else {
            let mut o = o.clone();
            let mut t = t.clone();

            // Where the bytes sit in the file is the layout's own business.
            o.offset = 0;
            t.offset = 0;
            assert_eq!(o, t, "section {name}");
        }
    }

    assert_eq!(ours.sections.len(), theirs.sections.len());
    // The assembler adds `ltmpN` section anchors; they are local and never referenced.
    let theirs_symbols: Vec<_> = theirs
        .symbols
        .iter()
        .filter(|s| !s.name.starts_with("ltmp"))
        .cloned()
        .collect();

    assert_eq!(ours.symbols, theirs_symbols);

    for (name, o) in &ours.relocs {
        // Entries are compared in file order: the addend entry precedes its entry in both.
        let mut o = o.clone();
        let mut t = theirs.relocs[name].clone();

        // Their table is in descending address order; ours is in the order the calls were made.
        o.sort_by_key(|r| (r.off, r.ty != 10));
        t.sort_by_key(|r| (r.off, r.ty != 10));
        assert_eq!(o, t, "relocations of {name}");
    }
}

#[test]
fn x64_matches_the_assembler() {
    same_as_the_assembler(Machine::X64);
}

#[test]
fn a64_matches_the_assembler() {
    same_as_the_assembler(Machine::A64);
}
