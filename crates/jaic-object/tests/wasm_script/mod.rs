//! Ours: sink calls and tool wrappers shared by the wasm writer tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;

use jaic_object::{
    Binding, Format, Machine, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionKind, SymKind,
    WasmTy,
};

/// `llvm-objdump` as `jaic` finds it.
pub(crate) fn llvm_objdump() -> std::path::PathBuf {
    test_support::toolchain::llvm_tool("llvm-objdump").unwrap_or_else(|e| panic!("{e}"))
}

/// The spec of a wasm object of `machine`.
pub(crate) fn spec(machine: Machine) -> ObjectSpec {
    ObjectSpec {
        format: Format::Wasm,
        machine,
        macos_min: None,
        function_sections: false,
    }
}

/// A fresh directory for one test: (the directory, its scratch directory).
pub(crate) fn dir(name: &str) -> (PathBuf, PathBuf) {
    let dir = std::env::temp_dir().join(format!("jaic-wasm-test-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    (dir.clone(), dir.join("scratch"))
}

/// Writes `script` through `jaic_object::create` to `dir/a.o`, checks the scratch files are
/// gone and returns the path.
pub(crate) fn write_to(
    dir: &Path,
    scratch: &Path,
    spec: ObjectSpec,
    script: impl for<'a> FnOnce(&mut dyn ObjectSink<'a>),
) -> PathBuf {
    let out = dir.join("a.o");
    let mut sink = jaic_object::create(spec, scratch).unwrap();

    script(&mut *sink);
    sink.finish(&out).unwrap();
    assert_eq!(
        std::fs::read_dir(scratch).unwrap().count(),
        0,
        "the scratch files are removed"
    );
    out
}

/// The bytes of the object `script` writes.
pub(crate) fn write(
    name: &str,
    spec: ObjectSpec,
    script: impl for<'a> FnOnce(&mut dyn ObjectSink<'a>),
) -> Vec<u8> {
    let (dir, scratch) = dir(name);
    let path = write_to(&dir, &scratch, spec, script);
    let bytes = std::fs::read(path).unwrap();

    std::fs::remove_dir_all(&dir).unwrap();
    bytes
}

/// Little-endian bytes of `v` as an unsigned LEB128 padded to `width` bytes.
pub(crate) fn padded(v: u64, width: usize) -> Vec<u8> {
    (0..width)
        .map(|i| {
            let b = ((v >> (7 * i)) & 0x7f) as u8;

            if i + 1 < width {
                b | 0x80
            } else {
                b
            }
        })
        .collect()
}

/// A hand-encoded program of the machine's width: `add`, an imported `proc_exit` and a
/// `_start` that loads `value` (7) from a data symbol, calls `add(value, 3)` and exits with the
/// sum. `indirect` calls `add` through the table instead. The exit code is 10.
pub(crate) fn exit_program(sink: &mut dyn ObjectSink<'_>, indirect: bool) {
    let w64 = sink.spec().machine == Machine::Wasm64;
    let text = sink.section(SectionKind::Text, 1);
    let data = sink.section(SectionKind::Data, 4);
    let at = sink.append(data, &[7, 0, 0, 0], 4);
    let value = sink.symbol("value", Binding::Global, SymKind::Data);

    sink.define(value, data, at, 4);

    let add = sink.symbol("add", Binding::Global, SymKind::Func);

    sink.wasm_signature(add, &[WasmTy::I32, WasmTy::I32], &[WasmTy::I32]);
    // No locals; local.get 0; local.get 1; i32.add; end.
    let body = [0x00, 0x20, 0x00, 0x20, 0x01, 0x6a, 0x0b];
    let at = sink.append(text, &body, 1);

    sink.define(add, text, at, body.len() as u64);

    let exit = sink.symbol("proc_exit", Binding::Global, SymKind::Func);

    sink.wasm_signature(exit, &[WasmTy::I32], &[]);
    sink.wasm_import_module(exit, "wasi_snapshot_preview1");

    let start = sink.symbol("_start", Binding::Global, SymKind::Func);
    let mut b = vec![0x00];
    let addr_ty = if w64 {
        0x42
    } else {
        0x41
    };
    let width = if w64 {
        10
    } else {
        5
    };

    // i32.const/i64.const <address of value>; i32.load; i32.const 3
    b.push(addr_ty);
    let mem_field = b.len();

    b.extend(vec![0; width]);
    b.extend([0x28, 0x02, 0x00, 0x41, 0x03]);

    let mut relocs = vec![(
        mem_field,
        RelocKind::WasmMemAddrSleb,
        RelocTarget::Sym(value),
    )];

    if indirect {
        // i32.const / i64.const <table index of add>; call_indirect <type> table 0
        b.push(addr_ty);
        relocs.push((
            b.len(),
            RelocKind::WasmTableIndexSleb,
            RelocTarget::Sym(add),
        ));
        b.extend(vec![0; width]);
        b.push(0x11);
        relocs.push((b.len(), RelocKind::WasmTypeIndexLeb, RelocTarget::Sym(add)));
        b.extend([0; 5]);
        b.push(0x00);
    } else {
        b.push(0x10);
        relocs.push((b.len(), RelocKind::WasmFuncIndexLeb, RelocTarget::Sym(add)));
        b.extend([0; 5]);
    }

    b.push(0x10);
    relocs.push((b.len(), RelocKind::WasmFuncIndexLeb, RelocTarget::Sym(exit)));
    b.extend([0; 5]);
    b.push(0x0b);

    sink.wasm_signature(start, &[], &[]);
    let at = sink.append(text, &b, 1);

    sink.define(start, text, at, b.len() as u64);

    for (off, kind, target) in relocs {
        let addend = 0;

        sink.reloc(text, at + off as u64, kind, target, addend);
    }
}

/// Runs `cmd` and returns its stdout; a failure or a missing tool panics with `hint`.
pub(crate) fn run(cmd: &mut Command, hint: &str) -> std::process::Output {
    let out = cmd
        .output()
        .unwrap_or_else(|e| panic!("{cmd:?} could not run ({e}); {hint}"));

    assert!(
        out.status.success(),
        "{cmd:?} failed: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

/// `object` linked into `dir/out.wasm` as `jaic` links (`jaic_native::link_wasm`), exporting
/// `_start`; the path.
pub(crate) fn link(dir: &Path, object: &Path, machine: Machine) -> PathBuf {
    link_exporting(dir, object, machine, &["_start"], &[])
}

/// As [`link`], exporting `exports` instead of `_start`, with `extra` linker arguments after.
pub(crate) fn link_exporting(
    dir: &Path,
    object: &Path,
    machine: Machine,
    exports: &[&str],
    extra: &[&str],
) -> PathBuf {
    let out = dir.join("out.wasm");

    jaic_native::link_wasm(&jaic_native::WasmLink {
        objects: &[object.to_path_buf()],
        memory64: machine == Machine::Wasm64,
        libraries: &[],
        library_dirs: &[],
        output: &out,
        has_start: false,
        strip_debug: false,
        extra_args: &exports
            .iter()
            .map(|e| format!("--export={e}").into())
            .chain(extra.iter().map(Into::into))
            .collect::<Vec<_>>(),
    })
    .unwrap_or_else(|e| panic!("{e}"));
    out
}

/// Node 24 (the harness's runner), found in `/opt/node24` or on `PATH`.
pub(crate) fn node() -> PathBuf {
    let candidates = [
        Some(PathBuf::from("/opt/node24/bin/node")),
        Some(PathBuf::from("node")),
    ];

    for c in candidates.into_iter().flatten() {
        let Ok(out) = Command::new(&c).arg("--version").output() else {
            continue;
        };
        let v = String::from_utf8_lossy(&out.stdout);
        let major: u32 = v
            .trim()
            .trim_start_matches('v')
            .split('.')
            .next()
            .and_then(|m| m.parse().ok())
            .unwrap_or(0);

        if major >= 24 {
            return c;
        }
    }

    panic!("Node 24 is needed to run wasm: download it from https://nodejs.org and put it on PATH");
}

/// Runs a linked module under `tools/wasi_run.ts`; its exit code.
pub(crate) fn run_module(module: &Path) -> i32 {
    let tool = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/wasi_run.ts");
    let out = Command::new(node())
        .arg("--no-warnings")
        .arg(tool)
        .arg(module)
        .output()
        .expect("node runs");

    eprintln!("{}", String::from_utf8_lossy(&out.stderr));
    out.status.code().expect("exited")
}

/// A data-heavy script: read-only, data and bss sections whose symbols cut segments, a table of
/// pointers with relocations against symbols and sections, a debug section, and weak, hidden and
/// local symbols. `w64` makes the pointers eight bytes.
pub(crate) fn data_script(s: &mut dyn ObjectSink<'_>, w64: bool) {
    let w: u64 = if w64 {
        8
    } else {
        4
    };
    let (mem, abs, table_ptr) = if w64 {
        (
            RelocKind::WasmMemAddrI64,
            RelocKind::Abs64,
            RelocKind::WasmTableIndexI64,
        )
    } else {
        (
            RelocKind::WasmMemAddrI32,
            RelocKind::Abs32,
            RelocKind::WasmTableIndexI32,
        )
    };
    let ro = s.section(SectionKind::ReadOnly, 8);
    let data = s.section(SectionKind::Data, 8);
    let bss = s.section(SectionKind::Bss, 16);
    let dbg = s.section(SectionKind::Dwarf("info"), 1);
    let text = s.section(SectionKind::Text, 1);

    let f = s.symbol("f", Binding::Weak, SymKind::Func);
    let at = s.append(text, &[0x00, 0x0b], 1);

    s.wasm_signature(f, &[], &[]);
    s.define(f, text, at, 2);

    let a = s.symbol("a", Binding::Hidden, SymKind::Data);
    let at_a = s.append(ro, b"hello\0", 1);

    s.define(a, ro, at_a, 6);

    let b = s.symbol("b", Binding::Global, SymKind::Data);
    let at_b = s.append(ro, &[1, 2, 3, 4, 5, 6, 7, 8], 8);

    s.define(b, ro, at_b, 8);

    // &a, &b + 4, a function pointer and a section-relative pointer to the third byte of `b`.
    let table = s.symbol("table", Binding::Global, SymKind::Data);
    let at_t = s.append(data, &vec![0; 4 * w as usize], 8);

    s.define(table, data, at_t, 4 * w);
    s.reloc(data, at_t, mem, RelocTarget::Sym(a), 0);
    s.reloc(data, at_t + w, abs, RelocTarget::Sym(b), 4);
    s.reloc(data, at_t + 2 * w, table_ptr, RelocTarget::Sym(f), 0);
    s.reloc(
        data,
        at_t + 3 * w,
        abs,
        RelocTarget::Section(ro),
        at_b as i64 + 2,
    );

    let z = s.symbol("z", Binding::Global, SymKind::Data);
    let at_z = s.append_zero(bss, 100, 16);

    s.define(z, bss, at_z, 100);

    let local = s.local_symbols(
        1,
        SymKind::Data,
        Box::new(|_, out| out.push_str("hidden_local")),
    );
    let at_l = s.append(data, &vec![9; w as usize], w as u32);

    s.define(local, data, at_l, w);
    s.reloc(data, at_l, mem, RelocTarget::Sym(local), 0);

    // `.debug_info` pointing at the function and at itself.
    s.append(dbg, &[0; 12], 1);
    s.reloc(dbg, 0, RelocKind::WasmFuncOffsetI32, RelocTarget::Sym(f), 1);
    s.reloc(dbg, 4, RelocKind::Abs32, RelocTarget::Section(text), 1);
    s.reloc(
        dbg,
        8,
        RelocKind::WasmSectionOffsetI32,
        RelocTarget::Section(dbg),
        4,
    );
}
