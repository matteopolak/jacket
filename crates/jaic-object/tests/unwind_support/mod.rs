//! Ours: shared helpers of the unwind-table tests: build an object from frames with the text sink,
//! assemble it with clang, and run the LLVM readers on it.
#![allow(dead_code)]
use std::path::PathBuf;
use std::process::Command;

use jaic_object::text::AsmSink;
use jaic_object::{
    Binding, Format, FrameDesc, Machine, ObjectSink, ObjectSpec, SectionKind, SymKind,
    unwind_writer,
};

/// The LLVM tool `name` as `jaic` finds it; a missing one fails the test with what to install.
pub(crate) fn llvm_tool(name: &str) -> std::path::PathBuf {
    test_support::toolchain::llvm_tool(name).unwrap_or_else(|e| panic!("{e}"))
}

/// The frame sizes the tests cover.
pub(crate) const SIZES: [u32; 4] = [0, 16, 4096, 1_000_000];

/// An object spec.
pub(crate) fn spec(format: Format, machine: Machine) -> ObjectSpec {
    ObjectSpec {
        format,
        machine,
        macos_min: None,
        function_sections: false,
    }
}

/// The frame of a function with the fixed prologue of this backend.
pub(crate) fn framed(machine: Machine, size: u32, saved: &[(u8, u32)]) -> FrameDesc {
    let (push, fp, end) = match (machine, size) {
        (Machine::X64, 0) => (1, 4, 4),
        (Machine::X64, 1..=127) => (1, 4, 8),
        (Machine::X64, _) => (1, 4, 11),
        (_, 0) => (4, 8, 8),
        _ => (4, 8, 16),
    };

    FrameDesc {
        func: jaic_object::SymId(0),
        code_len: 64,
        after_push: push,
        after_set_fp: fp,
        prologue_len: end,
        frame_size: size,
        saved: saved.to_vec(),
        frameless: false,
        epilogues: Vec::new(),
    }
}

/// A leaf helper without a frame.
pub(crate) fn frameless() -> FrameDesc {
    FrameDesc {
        func: jaic_object::SymId(0),
        code_len: 16,
        after_push: 0,
        after_set_fp: 0,
        prologue_len: 0,
        frame_size: 0,
        saved: Vec::new(),
        frameless: true,
        epilogues: Vec::new(),
    }
}

/// An object with one function `f0`, `f1`, ... per frame, filled with no-ops, and its unwind
/// tables. Returns the assembly text.
pub(crate) fn build(
    spec: &ObjectSpec,
    frames: &[FrameDesc],
) -> Result<String, jaic_object::ObjectError> {
    let mut sink = AsmSink::new(spec.clone());
    let text = sink.section(SectionKind::Text, 16);
    let nop: &[u8] = match spec.machine {
        Machine::X64 => &[0x90],
        _ => &[0x1f, 0x20, 0x03, 0xd5],
    };
    let mut writer = unwind_writer(spec)?.expect("this format has unwind tables");

    for (i, frame) in frames.iter().enumerate() {
        let sym = sink.symbol(&format!("f{i}"), Binding::Global, SymKind::Func);
        let code: Vec<u8> = nop
            .iter()
            .copied()
            .cycle()
            .take(frame.code_len as usize)
            .collect();
        let at = sink.append(text, &code, 16);

        sink.define(sym, text, at, u64::from(frame.code_len));
        writer.function(&FrameDesc {
            func: sym,
            ..frame.clone()
        });
    }

    writer.finish(&mut sink)?;
    Ok(sink.text())
}

/// A scratch directory of this test run.
pub(crate) fn dir(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("jaic-unwind-{name}-{}-{n}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Assembles `text` for `triple` with clang and returns the object file's path.
pub(crate) fn assemble(dir: &std::path::Path, triple: &str, text: &str) -> PathBuf {
    let (s, o) = (dir.join("a.s"), dir.join("a.o"));

    std::fs::write(&s, text).unwrap();
    let out = Command::new(llvm_tool("clang"))
        .args(["-c", "-x", "assembler", "-target", triple, "-o"])
        .arg(&o)
        .arg(&s)
        .output()
        .expect("clang could not run");

    assert!(
        out.status.success(),
        "{}\n{text}",
        String::from_utf8_lossy(&out.stderr)
    );
    o
}

/// The standard output of an LLVM tool.
pub(crate) fn llvm(tool: &str, args: &[&str], file: &std::path::Path) -> String {
    let out = Command::new(llvm_tool(tool))
        .args(args)
        .arg(file)
        .output()
        .unwrap_or_else(|e| panic!("{tool} could not run: {e}"));

    assert!(
        out.status.success(),
        "{tool}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
