// Conformance for docs/spec/procedures/procedures.md.
#import "Basic";
#import "String";

// Procedure values: a procedure is a value that can be stored, passed and returned.
add_one :: (x: int) -> int {
    return x + 1;
}

times_two :: (x: int) -> int {
    return x * 2;
}

apply :: (f: (int) -> int, x: int) -> int {
    return f(x);
}

pick :: (double: bool) -> ((int) -> int) {
    return ifx double then times_two else add_one;
}

// Parameters: compile-time arguments, a prototype with types only, `context`.
scaled :: ($factor: int, x: int) -> int {
    return x * factor;
}

Callback :: #type (int, float) -> bool;

accept_callback :: (cb: Callback) -> bool {
    return cb(1, 2.0);
}

context_user :: () -> *void {
    return context.allocator.data;
}

// Caller location.
line_of_caller :: (loc := #caller_location) -> int {
    return loc.line_number;
}

file_of_caller :: (loc := #caller_location) -> string {
    return loc.fully_pathed_filename;
}

// Body: a procedure may return before its end.
classify :: (n: int) -> string {
    if n < 0 return "negative";
    if n == 0 return "zero";
    return "positive";
}

// Calls: a type is an argument value; #procedure_of_call names a call's target.
size_of_type :: (T: Type) -> int {
    return ifx T == int then 8 else 0;
}

first_overload :: (x: int) -> int {
    return 1;
}

first_overload :: (x: float) -> int {
    return 2;
}

called_by_call :: #procedure_of_call first_overload(1.0);

// Procedures in structs: a namespace, not a member.
Host :: struct {
    value: int;
    build :: (v: int) -> Host {
        return .{ v };
    }
    LIMIT :: 9;
    triple :: (h: Host) -> int {
        return h.value * 3;
    }
}

// Procedure types: arrays of procedures, stored in struct members.
Table :: struct {
    ops: [2] (int) -> int;
    name: string;
}

inlined_one :: inline (v: int) -> int {
    return v + 1;
}

// Calling convention: #c_call with C-sized parameters.
c_style :: (n_code: s32, wparam: u64, lparam: s64) -> s64 #c_call {
    return n_code + xx wparam + lparam;
}

// Inlining and other markers compile and run.
old_api :: (x: int) -> int #deprecated "use new_api" {
    return x + 1;
}

quiet :: (x: int) -> int #no_debug {
    return x * 3;
}

// Declaration: a header may depend on a declaration that comes later.
widen :: (v: Later_Type) -> Later_Type {
    return v + 1;
}

Later_Type :: s64;

main :: () {
    // Procedure values.
    f := add_one;

    assert(f(1) == 2, "stored in a variable");
    assert(apply(times_two, 4) == 8 && apply(f, 4) == 5, "passed as an argument");
    assert(pick(true)(5) == 10 && pick(false)(5) == 6, "returned as a value");
    table := Table.{ ops = .[add_one, times_two], name = "ops" };

    assert(table.ops[0](3) == 4 && table.ops[1](3) == 6, "arrays and struct members hold procedures");
    ops: [2] (int) -> int = .[add_one, times_two];

    assert(ops[1](ops[0](1)) == 4, "an array of procedures");

    lam := (x: int) -> int {
        return x + 100;
    };

    assert(lam(1) == 101 && apply(lam, 1) == 101, "a lambda is a procedure value");
    assert(apply((x: int) -> int {
        return x - 1;
    }, 5) == 4, "a lambda as an argument");

    // Parameters.
    assert(scaled(3, 5) == 15, "a compile-time argument");
    assert(accept_callback((a: int, b: float) -> bool {
        return a < b;
    }), "a procedure type with unnamed parameters");
    assert(context_user() == context.allocator.data, "every procedure has a context parameter");

    // Caller location.
    here := #line;
    at := line_of_caller();

    assert(at == here + 1, "the call site line");
    assert(ends_with(file_of_caller(), "procedures.jai"), "the call site file");

    // Declaration: the header names a type declared after the procedure.
    assert(widen(1) == 2, "header depends on a later declaration");

    // Body.
    assert(classify(-1) == "negative" && classify(0) == "zero" && classify(5) == "positive", "early return");

    // Calls.
    assert(size_of_type(int) == 8 && size_of_type(float) == 0, "a type passed as a value");
    assert(called_by_call(1.0) == 2, "#procedure_of_call");

    // Calls: a procedure may be used before its declaration within an imperative scope.
    assert(declared_below(2) == 4, "a local procedure used before its declaration");

    declared_below :: (v: int) -> int {
        return v * 2;
    }

    // A procedure value may be called with inlining disabled.
    assert(no_inline add_one(1) == 2 && no_inline apply(f, 1) == 2, "a call with inlining disabled");
    assert(no_inline inlined_one(1) == 2, "no_inline on an inline procedure");
    through := add_one;

    assert(no_inline through(1) == 2, "a procedure value called with inlining disabled");

    // Procedures in structs.
    h := Host.build(4);

    assert(h.value == 4 && Host.triple(h) == 12 && Host.LIMIT == 9, "a struct as a namespace");
    assert(size_of(Host) == 8, "a const procedure takes no room in instances");
    data_members := 0;
    for type_info(Host).members if (it.flags & .CONSTANT) == 0 data_members += 1;

    assert(data_members == 1, "procedures are not data members");

    // Calling convention.
    push_context {
        assert(c_style(1, 2, 3) == 6, "a #c_call procedure");
    }

    // Markers.
    assert(old_api(1) == 2 && quiet(2) == 6, "#deprecated and #no_debug");

    // A procedure may be called before its declaration at file scope.
    assert(never_called_later() == 3, "declaration order at file scope is free");

    print("ok\n");
}

never_called_later :: () -> int {
    return 3;
}
