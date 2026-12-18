//! An argument that fits a parameter without conversion beats one that needs a conversion,
//! whether or not the exact parameter is polymorphic; among equal fits a plain one wins.
//!
//! Cites: [@jblow-stream-2023-03-30-highlight-programming-language-q, 0:54:18], [@jblow-stream-2020-01-07-metaprogramming-stuff-2, 1:44:45]
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

fn accepts(source: &str) {
    if let Err(message) = outcome(source) {
        panic!("{source}: {message}");
    }
}

#[test]
fn a_polymorphic_pointer_parameter_beats_a_void_pointer() {
    accepts(
        "Signal :: struct(T: Type) { value: T; }
        release :: (m: *void) -> u8 { return 1; }
        release :: (s: *Signal($T)) -> u16 { return 2; }
        main :: () {
            s: Signal(int);
            #assert(type_of(release(*s)) == u16);
        }",
    );
}

#[test]
fn a_struct_pointer_parameter_beats_a_void_pointer() {
    accepts(
        "Cell :: struct { value: int; }
        release :: (m: *void) -> u8 { return 1; }
        release :: (c: *Cell) -> u16 { return 2; }
        main :: () {
            c: Cell;
            #assert(type_of(release(*c)) == u16);
        }",
    );
}

#[test]
fn a_void_pointer_still_takes_what_nothing_else_does() {
    accepts(
        "Signal :: struct(T: Type) { value: T; }
        release :: (m: *void) -> u8 { return 1; }
        release :: (s: *Signal($T)) -> u16 { return 2; }
        main :: () {
            n: int;
            #assert(type_of(release(*n)) == u8);
        }",
    );
}

#[test]
fn a_plain_parameter_beats_an_equal_polymorphic_one() {
    accepts(
        "release :: (x: s64) -> u8 { return 1; }
        release :: (x: $T) -> u16 { return 2; }
        main :: () {
            a: s64;
            b: s32;
            #assert(type_of(release(a)) == u8);
            #assert(type_of(release(b)) == u8);
        }",
    );
}

#[test]
fn equally_good_polymorphic_pointer_overloads_are_ambiguous() {
    let message = outcome(
        "Signal :: struct(T: Type) { value: T; }
        release :: (s: *Signal($T)) -> u8 { return 1; }
        release :: (s: *Signal($U)) -> u16 { return 2; }
        main :: () { s: Signal(int); release(*s); }",
    )
    .expect_err("ambiguous");

    assert!(
        message.contains("is ambiguous for these arguments"),
        "{message}"
    );
}

#[test]
fn a_plain_parameter_beats_a_constant_parameter_of_the_same_type() {
    accepts(
        "g :: ($packed: u32) -> u8 { return 1; }
        g :: (value: u32) -> u16 { return 2; }
        main :: () {
            #assert(type_of(g(0x10)) == u16);
            v: u32 = 3;
            #assert(type_of(g(v)) == u16);
        }",
    );
}
