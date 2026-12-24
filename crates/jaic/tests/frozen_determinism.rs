//! Values frozen out of compile-time memory do not depend on where the interpreter put it.
//!
//! Ours: jaic's internals: interpreter, memory, IR and compile limits
use std::sync::Arc;

use jaic::sema::{Compiler, NativeFs, Options, ProgramSource};

/// Every global of a build of `source`: name, initial bytes and relocation offsets.
fn globals(source: &str) -> Vec<(String, Vec<u8>, Vec<u64>)> {
    let stdlib = test_support::repo::stdlib();
    let mut options = Options::host();

    options.import_paths = vec![stdlib.clone()];
    options.set_stdlib(&NativeFs, &stdlib);
    let mut c = Compiler::new(options, Arc::new(NativeFs));

    if let Err(e) = c.compile_sources(&[ProgramSource::String(source.into())]) {
        panic!("{}", e.render(&c.src.sources));
    }

    c.out
        .program
        .globals
        .iter()
        .map(|g| {
            (
                g.name.clone(),
                g.init.clone(),
                g.relocs.iter().map(|r| r.offset).collect(),
            )
        })
        .collect()
}

fn assert_same_twice(source: &str) {
    let first = globals(source);
    // Allocations in between move where the interpreter's next blocks land.
    let _ballast: Vec<Vec<u8>> = (1..64).map(|n| vec![1; n * 997]).collect();
    let second = globals(source);

    assert_eq!(first.len(), second.len(), "different globals");

    for (a, b) in first.iter().zip(&second) {
        assert_eq!(a, b, "global `{}` differs between builds", a.0);
    }
}

#[test]
fn opaque_pointers_in_a_frozen_value_do_not_carry_addresses() {
    assert_same_twice(
        r#"
        #import "Basic";
        Holder :: struct { count: int; token: *void; }
        make :: () -> Holder { h: Holder; h.count = 3; h.token = New(int); return h; }
        VALUE :: #run make();
        main :: () { x := VALUE; }
        "#,
    );
}

#[test]
fn unions_in_a_frozen_value_do_not_carry_addresses() {
    assert_same_twice(
        r#"
        #import "Basic";
        Either :: union { number: int; pointer: *u8; }
        Holder :: struct { count: int; either: Either; }
        make :: () -> Holder { h: Holder; h.count = 3; h.either.pointer = cast(*u8) New(int); return h; }
        VALUE :: #run make();
        main :: () { x := VALUE; }
        "#,
    );
}

#[test]
fn padding_in_a_frozen_value_is_zero() {
    let globals = globals(
        r#"
        #import "Basic";
        Gap :: struct { a: u8; b: u32; c: u8; #overlay(b) d: u8; }
        Placed :: struct { a: u8; b: u64; #place a; c: u64; d: u64; }
        Outer :: struct { first: u16; gaps: [2] Gap; last: u8; end: u8 #align 16; }
        write_stack :: () -> s64 {
            words: [128] s64;
            for * words it.* = -1;
            sum := 0;
            for words sum += it;
            return sum;
        }
        make :: () -> Outer {
            o: Outer = ---;
            o.first = 1; o.last = 6; o.end = 7;
            for * o.gaps { it.a = 2; it.b = 3; it.c = 5; }
            return o;
        }
        make_placed :: () -> Placed { p: Placed = ---; p.d = 9; p.c = 0x0807_0605_0403_0201; return p; }
        view :: () -> [] Gap {
            gaps := NewArray(2, Gap, initialized = false);
            memset(gaps.data, 0xff, 2 * size_of(Gap));
            for * gaps { it.a = 2; it.b = 3; it.c = 5; }
            return gaps;
        }
        WRITTEN :: #run write_stack();
        value := #run make();
        placed := #run make_placed();
        gaps := #run view();
        main :: () { assert(WRITTEN < 0 && value.first == 1 && gaps.count == 2 && placed.d == 9); }
        "#,
    );
    let gap = [2, 0, 0, 0, 3, 0, 0, 0, 5, 0, 0, 0];
    let two = [gap, gap].concat();
    let mut outer = vec![1, 0, 0, 0];

    outer.extend(&two);
    outer.extend([6, 0, 0, 0, 7]);
    outer.resize(48, 0);

    let value = globals.iter().find(|g| g.0 == "value").unwrap();
    let frozen = globals.iter().find(|g| g.0 == "frozen").unwrap();

    let placed = globals.iter().find(|g| g.0 == "placed").unwrap();

    assert_eq!(value.1, outer);
    // `c` holds what lies between `a` and `b`.
    assert_eq!(placed.1, [1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(frozen.1[..two.len()], two);
}
