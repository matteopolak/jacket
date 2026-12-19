//! Ours: hand-encoded wasm modules written by the sink, linked by `wasm-ld` and run under node's
//! WASI, for wasm32 and wasm64.

mod wasm_script;

use std::process::Command;

use jaic_object::Machine;
use wasm_script::{dir, exit_program, node, run, run_module, spec, write_to};
use wasm_script::{link, link_exporting};

fn links_and_runs(name: &str, machine: Machine, indirect: bool) {
    let (dir, scratch) = dir(name);
    let object = write_to(&dir, &scratch, spec(machine), |s| exit_program(s, indirect));
    let module = link(&dir, &object, machine);

    assert_eq!(run_module(&module), 10);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn wasm32_add_data_and_import_link_and_run() {
    links_and_runs("run32", Machine::Wasm32, false);
}

#[test]
fn wasm64_add_data_and_import_link_and_run() {
    links_and_runs("run64", Machine::Wasm64, false);
}

#[test]
fn wasm32_indirect_call_links_and_runs() {
    links_and_runs("ind32", Machine::Wasm32, true);
}

#[test]
fn wasm64_indirect_call_links_and_runs() {
    links_and_runs("ind64", Machine::Wasm64, true);
}

/// Links the data script of `wasm.rs`' twin and checks the linked memory from node: every
/// pointer of the table lands on the bytes it names, the weak function is in the table, bss is
/// zero.
#[test]
fn linked_data_pointers_land_on_their_targets() {
    for machine in [Machine::Wasm32, Machine::Wasm64] {
        let (dir, scratch) = dir(&format!("data-{machine:?}"));
        let object = write_to(&dir, &scratch, spec(machine), |s| {
            wasm_script::data_script(s, machine == Machine::Wasm64);
        });
        let out = link_exporting(&dir, &object, machine, &["table", "z"], &["--export-table"]);

        let js = r"
            const fs = require('fs');
            const wide = process.argv[2] === '64';
            const m = new WebAssembly.Module(fs.readFileSync(process.argv[1]));
            const i = new WebAssembly.Instance(m, {});
            const u8 = new Uint8Array(i.exports.memory.buffer);
            const dv = new DataView(i.exports.memory.buffer);
            const addr = (g) => Number(g.value);
            const t = addr(i.exports.table);
            const word = (at) => wide ? Number(dv.getBigUint64(at, true)) : dv.getUint32(at, true);
            const w = wide ? 8 : 4;
            const text = (at) => String.fromCharCode(...u8.slice(at, at + 5));
            if (text(word(t)) !== 'hello') throw new Error('a');
            const b = word(t + w) - 4;
            if (u8[b] !== 1 || u8[b + 7] !== 8) throw new Error('b');
            if (typeof i.exports.__indirect_function_table.get(wide ? BigInt(word(t + 2 * w)) : word(t + 2 * w)) !== 'function') throw new Error('f');
            if (u8[word(t + 3 * w)] !== 3) throw new Error('section pointer');
            const z = addr(i.exports.z);
            if (u8.slice(z, z + 100).some((x) => x !== 0)) throw new Error('bss');
            if (z % 16 !== 0) throw new Error('bss alignment');
        ";

        run(
            Command::new(node())
                .arg("-e")
                .arg(js)
                .arg(&out)
                .arg(if machine == Machine::Wasm64 {
                    "64"
                } else {
                    "32"
                }),
            "Node 24 is needed",
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The imported `__stack_pointer` global: a function reads it, and the linked module still
/// runs (for both widths).
#[test]
fn stack_pointer_global_is_imported_and_linked() {
    use jaic_object::{Binding, ObjectSink, RelocKind, RelocTarget, SectionKind, SymKind, WasmTy};

    for machine in [Machine::Wasm32, Machine::Wasm64] {
        let (dir, scratch) = dir(&format!("sp-{machine:?}"));
        let object = write_to(
            &dir,
            &scratch,
            spec(machine),
            |s: &mut dyn ObjectSink<'_>| {
                let text = s.section(SectionKind::Text, 1);
                let sp = s.symbol("__stack_pointer", Binding::Global, SymKind::Data);
                let exit = s.symbol("proc_exit", Binding::Global, SymKind::Func);
                let start = s.symbol("_start", Binding::Global, SymKind::Func);

                s.wasm_signature(exit, &[WasmTy::I32], &[]);
                s.wasm_import_module(exit, "wasi_snapshot_preview1");
                s.wasm_signature(start, &[], &[]);
                // global.get __stack_pointer; drop; i32.const 4; call proc_exit; end
                let body = [
                    0x00, 0x23, 0x80, 0x80, 0x80, 0x80, 0x00, 0x1a, 0x41, 0x04, 0x10, 0x80, 0x80,
                    0x80, 0x80, 0x00, 0x0b,
                ];
                let at = s.append(text, &body, 1);

                s.define(start, text, at, body.len() as u64);
                s.reloc(
                    text,
                    at + 2,
                    RelocKind::WasmGlobalIndexLeb,
                    RelocTarget::Sym(sp),
                    0,
                );
                s.reloc(
                    text,
                    at + 11,
                    RelocKind::WasmFuncIndexLeb,
                    RelocTarget::Sym(exit),
                    0,
                );
            },
        );
        let module = link(&dir, &object, machine);

        assert_eq!(run_module(&module), 4);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
