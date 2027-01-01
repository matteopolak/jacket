// Conformance checks for docs/spec/macros/macros.md.
#import "Basic";

// Declaration: `#expand` follows the parameter list, or the return type.
nothing :: (caller := #scope_caller) #expand {
    caller.hits += 1;
}

is_big :: (n: int) -> bool #expand {
    return n > 10;
}

// Parameters: a Code parameter next to typed ones; other parameters are polymorphic.
repeat :: (times: int, body: Code) #expand {
    for 1..times {
        #insert body;
    }
}

describe :: (v: $T) -> string #expand {
    #if T == int return "int";
    else #if T == string return "string";
    else return "other";
}

// A macro passed through a constant parameter.
apply_twice :: ($f: (u32) -> u32, a: u32) -> u32 {
    return f(f(a));
}

add2 :: (a: u32) -> u32 #expand {
    return a + 2;
}

// Expansion: each use is expanded at its call site; the body may hold a switch and `defer`.
classify :: (n: int) -> string #expand {
    if n == {
        case 1; return "one";
        case 2; return "two";
        case; return "many";
    }
}

with_defer :: (caller := #scope_caller) #expand {
    defer caller.log += 1;
}

// Compile-time execution: `#run` in a macro body runs for each expansion.
folded :: () -> int #expand {
    v :: #run 6 * 7;
    return v;
}

// Overloading and recursion: macros and functions share a name; a macro calls a macro; recursion
// is bounded by a compile-time condition.
pick :: (x: int) -> string #expand {
    return "macro";
}

pick :: (x: string) -> string {
    return "function";
}

inner :: (x: int) -> int #expand {
    return x + 1;
}

outer :: (x: int) -> int #expand {
    return inner(x) * 2;
}

sum_to :: ($N: int) -> int #expand {
    #if N <= 0 return 0;
    else return N + sum_to(N - 1);
}

// Scope and hygiene.
uses_t :: () -> int #expand {
    t := 100;
    t += 1;
    return t;
}

exports :: () #expand {
    `made := 5;
}

reads_caller :: (caller := #scope_caller) -> int #expand {
    return caller.seen * 2;
}

// Return: leaves the macro, not the enclosing procedure.
early :: (flag: bool) -> int #expand {
    if flag return 1;
    return 2;
}

leave_caller :: () #expand {
    return,invoker 99;
}

caller_continues :: () -> int {
    r := early(true);
    return r + 10;
}

caller_left :: () -> int {
    leave_caller();
    return 0;
}

// Macros have no declaration-order constraints: `declared_last` is used in main before this line.
declared_last :: (x: int) -> int #expand {
    return x + 1;
}

// Expansion: a macro body can contain an `if ==` case block or an `#import`, and it can refer to
// the procedure that contains it.
root_of :: (n: int) -> float #expand {
    Math :: #import "Math";

    if n == {
        case 0; return 0;
        case; return Math.sqrt(cast(float) n);
    }
}

countdown :: (n: int) -> int {
    again :: () -> int #expand {
        if n <= 0 return 0;
        return countdown(n - 1) + n;
    }

    return again();
}

// Compile-time execution: a `#run` in a macro body runs once for each expansion.
#no_reset runs := 0;

next_run :: () -> int {
    runs += 1;
    return runs;
}

numbered :: () -> int #expand {
    v :: #run next_run();
    return v;
}

// Named results are bound in the body, as in a procedure.
assigned :: () -> (r: int) #expand {
    r = 5;
}

defaulted :: () -> (a: int, b := 7) #expand {
    a = 1;
}

partly :: () -> (a: int, b := 9) #expand {
    return 1;
}

reordered :: () -> (a: int, b: int) #expand {
    return b = 2, a = 1;
}

after_defer :: () -> (r: int) #expand {
    defer r += 1;
    r = 10;
}

kept :: () -> (r: int) #expand {
    defer r = 100;
    return 8;
}

check_named_results :: () {
    a, b := defaulted();
    c, d := partly();
    e, f := reordered();

    assert(assigned() == 5);
    assert(a == 1 && b == 7 && c == 1 && d == 9 && e == 1 && f == 2);
    assert(after_defer() == 11 && kept() == 8);
}

main :: () {
    check_named_results();
    #run check_named_results();
    // A macro with an empty parameter list, and one with a return type.
    hits := 0;

    nothing();
    nothing();
    assert(hits == 2, "empty parameter list");
    assert(is_big(11) && !is_big(3), "bool-returning macro");

    // Code parameter beside a typed one.
    count := 0;

    repeat(3, #code count += 2);
    assert(count == 6, "Code argument is inserted at the use");

    // Parameters are polymorphic over their arguments' types.
    assert(describe(1) == "int" && describe("s") == "string" && describe(1.5) == "other", "polymorphic parameter");

    // An #expand procedure supplied through a constant parameter.
    assert(apply_twice(add2, 0) == 4, "macro as a $f argument");

    // Expansion into a switch; defer in the expansion runs at the end of the expansion.
    assert(classify(1) == "one" && classify(2) == "two" && classify(9) == "many", "switch in a macro");
    log := 0;

    with_defer();
    assert(log == 1, "defer inside a macro");

    // Compile-time execution.
    assert(folded() == 42, "#run in a macro");

    // Overloading and recursion.
    assert(pick(1) == "macro" && pick("a") == "function", "macro and function overloads");
    assert(outer(4) == 10, "macro calling a macro");
    assert(sum_to(4) == 10, "bounded recursion");

    // Hygiene: the macro's `t` neither collides with nor changes the caller's.
    t := 7;

    assert(uses_t() == 101 && t == 7, "macro locals are hygienic");

    // A backtick exports a name to the caller's scope and reads the caller's locals.
    exports();
    assert(made == 5, "backtick export");
    seen := 21;

    assert(reads_caller() == 42, "backtick read");

    // Return leaves the macro only, unless the backtick names the caller.
    assert(caller_continues() == 11, "return inside a macro");
    assert(caller_left() == 99, "backtick return leaves the caller");

    // Macros have no declaration-order constraints.
    assert(declared_last(1) == 2, "macro used before its declaration");

    // A macro declared inside a procedure uses that procedure's variables.
    local_base := 40;

    local_add :: (x: int) -> int #expand {
        return x + local_base;
    }

    assert(local_add(2) == 42, "macro declared in a procedure body");

    assert(root_of(16) == 4 && root_of(0) == 0, "`#import` and a case block in a macro body");
    assert(countdown(3) == 6, "a macro uses the procedure that contains it");

    first := numbered();
    second := numbered();

    assert(first != second, "`#run` in a macro runs for each expansion");

    print("ok\n");
}

// not yet: the page declares macro parameters of the types `reg` and `_reg` that take a register
// value, as in `add_regs :: (c: reg, d: _reg) #expand { #asm { add c, d; } }`, but jaic reports
// `reg` as an unknown identifier.
//
//     add_regs :: (c: reg, d: _reg) #expand {
//         #asm {
//             add c, d;
//         }
//     }
