// Spec conformance: docs/spec/compile-time/directives-run.md
#import "Basic";
#import "String";

// Form: the operand may be an expression, a procedure call or a block, and a block need not
// produce a value.
SQUARE_TEN :: #run 10 * 10;

triple :: () -> int, string, float64 {
    return 3, "three", 3.0;
}

sum_to :: (n: int) -> int {
    sum := 0;
    for 1..n sum += it;
    return sum;
}

SUM_TO_FOUR :: #run sum_to(4);

#run {
    block_side_effect := 1;
    assert(block_side_effect == 1);
}

// Compile-time execution and constants: a `::` binding takes the result, and the result can
// be the condition of an `#if`.
IS_BIG :: #run SQUARE_TEN > 50;

#if #run SQUARE_TEN > 50 {
    BIG_BRANCH :: 1;
} else {
    BIG_BRANCH :: 2;
}

// A procedure call is invoked at compile time; every returned value is passed along.
ONE, TWO, THREE :: #run triple();

fib :: (n: int) -> int {
    if n < 2 return n;
    return fib(n - 1) + fib(n - 2);
}

FIB_15 :: #run fib(15);

// A procedure run at compile time may return a type.
pick_type :: (wide: bool) -> Type {
    if wide return s64;
    return u8;
}

Picked :: #run pick_type(false);

// A `#run` reaches constants defined in the same scope.
BASE :: 40;
BASE_PLUS_TWO :: #run BASE + 2;

// Global state changed by compile-time code is not part of the running program.
counter := 5;

bump_counter :: () -> int {
    counter += 1;
    return counter;
}

BUMPED :: #run bump_counter();

// A nested `#run` resolves, through any number of layers.
inner_value :: () -> int {
    return #run 3 * 3;
}

OUTER_VALUE :: #run inner_value() + 1;

// String literals can be joined and transformed while compiling.
JOINED :: #run join("alpha", "-", "beta");
UPPER :: #run to_upper_copy(JOINED);

// stallable directives behave as `#run` otherwise.
STALLED :: #run,stallable 6 * 7;

// `#assert` accepts the stallable flag as well.
#assert,stallable true;

// `#run,host` uses the host's workspace; here the host is the only one.
HOSTED :: #run,host 2 + 3;
// Without a cross build a plain `#run` and `#run,host` describe the same machine.
#assert #run,host OS == #run OS;

// A `#run` inside a macro definition does not execute while the definition is processed.
never_expanded :: () #expand {
    #run assert(false, "a macro definition does not run its #run");
}

// Within a struct, a `#run` sees the parameters fixed by each instantiation.
Sized :: struct($N: int) {
    doubled :: #run N * 2;
}

// `#insert #run` is the form that runs code and inserts what it returns.
#insert #run tprint("generated_constant :: %;", BASE + 3);

// A `#run` writes its output before the program runs.
#run print("");

// "Constants": each `#run` starts from the initial value of every global, whatever earlier ones stored.
shared_by_runs := 5;

bump_shared :: () -> int {
    shared_by_runs += 1;
    return shared_by_runs;
}

FIRST_BUMP :: #run bump_shared();
SECOND_BUMP :: #run bump_shared();

// A `#no_reset` variable keeps its value, from one `#run` to the next and into the program.
#no_reset kept_by_runs := 5;

bump_kept :: () -> int {
    kept_by_runs += 1;
    return kept_by_runs;
}

FIRST_KEPT :: #run bump_kept();
SECOND_KEPT :: #run bump_kept();

// "Nesting and strings" / "Blocks inside procedures": a block in a procedure runs when the procedure is
// compiled, and its value is a constant.
block_in_procedure :: () -> int {
    a := #run -> int {
        return 5;
    };

    return a;
}

main :: () {
    assert(FIRST_BUMP == 6 && SECOND_BUMP == 6 && shared_by_runs == 5);
    assert(FIRST_KEPT == 6 && SECOND_KEPT == 7 && kept_by_runs == 7);
    assert(block_in_procedure() == 5);

    assert(SQUARE_TEN == 100);
    assert(SUM_TO_FOUR == 10);
    assert(IS_BIG);
    assert(BIG_BRANCH == 1);

    assert(ONE == 3 && TWO == "three" && THREE == 3.0);
    assert(FIB_15 == 610);

    local_a, local_b, local_c := #run triple();

    assert(local_a == 3 && local_b == "three" && local_c == 3.0);

    assert(type_of(Picked) == Type && size_of(Picked) == 1);

    assert(BASE_PLUS_TWO == 42);

    // The result was fixed while compiling; the global is back at its initial value at runtime.
    assert(BUMPED == 6);
    assert(counter == 5);

    assert(OUTER_VALUE == 10);
    assert(JOINED == "alpha-beta" && UPPER == "ALPHA-BETA");
    assert(STALLED == 42);
    assert(HOSTED == 5);
    assert(Sized(3).doubled == 6 && Sized(10).doubled == 20);
    assert(generated_constant == 43);

    // A result is a compile-time constant, so it can size an array.
    sized: [SQUARE_TEN / 10] u8;

    assert(sized.count == 10);
}
