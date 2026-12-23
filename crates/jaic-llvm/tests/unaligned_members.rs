//! Ours: a member that the layout places below its type's alignment, through `#align N` or
//! `#no_padding`, is read and written without assuming that alignment.
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic_llvm::{OptLevel, emit_object};
use test_support::{TempDir, ir};

/// The unoptimized LLVM IR of `source` for the host.
fn llvm_ir(source: &str) -> String {
    let dir = TempDir::new("unaligned-members");
    let mut options = Options::host();

    options.runtime_support = false;
    let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

    if let Err(e) = compiler.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", e.render(&compiler.src.sources));
    }

    let options = jaic_llvm::Options {
        opt_level: OptLevel::O0,
        emit_ir: Some(dir.join("out.ll")),
        ..Default::default()
    };

    emit_object(&mut compiler.out.program, &options, &dir.join("out.o")).unwrap();
    // LLVM writes text files with CRLF on Windows.
    std::fs::read_to_string(dir.join("out.ll"))
        .unwrap()
        .replace("\r\n", "\n")
}

#[test]
fn an_under_aligned_member_is_accessed_byte_aligned() {
    let text = llvm_ir(
        r#"
Low :: struct { a: u8; d: float64 #align 1; }
Packed :: struct { d: float64; tail: u8; } #no_padding
Outer :: struct { a: u8; inner: Inner #align 1; }
Inner :: struct { n: s64; }
Run :: struct { a: u8; values: [4] u32 #align 1; }
Holder :: struct { a: u8; using low: Low #align 1; }
Natural :: struct { a: u8; d: float64; }

#program_export "store_member"
store_member :: (p: *Low, v: float64) #c_call { p.d = v; }
#program_export "load_member"
load_member :: (p: *Low) -> float64 #c_call { return p.d; }
#program_export "load_element_of_packed"
load_element_of_packed :: (p: *Packed) -> float64 #c_call { return p[1].d; }
#program_export "load_nested"
load_nested :: (p: *Outer) -> s64 #c_call { return p.inner.n; }
#program_export "load_array_member"
load_array_member :: (p: *Run, i: s64) -> u32 #c_call { return p.values[i]; }
#program_export "load_through_using"
load_through_using :: (p: *Holder) -> float64 #c_call { return p.d; }
Deep :: struct { a: u8; outer: Outer #align 1; }
#program_export "load_two_deep"
load_two_deep :: (p: *Deep) -> s64 #c_call { return p.outer.inner.n; }
#program_export "sum_by_value"
sum_by_value :: (p: *Run) -> u32 #c_call { total: u32; for p.values total += it; return total; }
#program_export "clear_by_pointer"
clear_by_pointer :: (p: *Run) #c_call { for *p.values it.* = 0; }
Records :: struct { a: u8; items: [2] Inner #align 1; }
#program_export "load_from_element"
load_from_element :: (p: *Records, i: s64) -> s64 #c_call { return p.items[i].n; }
#program_export "sum_records"
sum_records :: (p: *Records) -> s64 #c_call { total: s64; for p.items total += it.n; return total; }
#program_export "make_literal"
make_literal :: (out: *Low, v: float64) #c_call { out.* = .{1, v}; }
#program_export "load_natural"
load_natural :: (p: *Natural) -> float64 #c_call { return p.d; }
"#,
    );

    for name in [
        "store_member",
        "load_member",
        "load_element_of_packed",
        "load_nested",
        "load_array_member",
        "load_through_using",
        "make_literal",
        "load_two_deep",
        "sum_by_value",
        "clear_by_pointer",
        "load_from_element",
        "sum_records",
    ] {
        ir::assert_function_contains(&text, name, ", align 1\n");
    }

    let natural = ir::function(&text, "load_natural").expect("the function");

    assert!(!natural.contains(", align 1\n"), "{natural}");
}
