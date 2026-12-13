//! A member written after `#place`, or typed `void`, takes no value in a positional literal.
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

#[test]
fn a_placed_member_is_left_out_of_a_positional_literal() {
    let result = outcome(
        "Quad :: struct { x, y, z, w: float; }
        Color :: struct {
            r, g, b: float;
            a: float = 1;
            #place r;
            using #as vec: Quad;
        }
        white :: Color.{1, 2, 3, 4};
        #assert(white.r == 1 && white.a == 4);
        #assert(white.vec.x == 1 && white.vec.w == 4);",
    );

    assert_eq!(result, Ok(()));
}

#[test]
fn a_void_member_is_left_out_of_a_positional_literal() {
    let result = outcome(
        "Pair :: struct($T: Type) {
            x, y: T;
            note: void;
        }
        made := Pair(u32).{1600, 900};
        #assert(made.x == 1600 && made.y == 900);",
    );

    assert_eq!(result, Ok(()));
}
