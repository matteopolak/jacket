//! Calls through a procedure type take its parameter defaults, also after a variadic parameter.
use test_support::compiler::compile_source;

fn outcome(source: &str) -> Result<(), String> {
    let (c, result) = compile_source(source);
    result.map_err(|error| error.render(&c.src.sources))
}

#[test]
fn a_defaulted_parameter_after_a_variadic_one_is_optional_through_a_type() {
    let result = outcome(
        "Callback :: #type (text: string, rest: ..int, extra := 4) -> int;
        total :: (text: string, rest: ..int, extra := 4) -> int {
            sum := extra + text.count;
            for rest sum += it;
            return sum;
        }
        Holder :: struct { cb: Callback; }
        run :: () -> int {
            holder: Holder;
            holder.cb = total;
            return holder.cb(\"ab\") + holder.cb(\"ab\", 1, 2);
        }
        #assert #run run() == 15;",
    );

    assert_eq!(result, Ok(()));
}
