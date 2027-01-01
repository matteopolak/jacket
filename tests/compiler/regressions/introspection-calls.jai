// What a metaprogram reads of calls: which overload each one names, its arguments as written and in
// the procedure's order, and the instances of polymorphic procedures.
// Cites: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 1:32:54]
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

SOURCE :: #string JAI
#import "Basic";

by :: (a: int) -> int { return a; }
by :: (a: string) -> int { return a.count; }
by :: (a: int, b: int) -> int { return a + b; }
named :: (first: int, second := 20, third := "x") -> int { return first * 100 + second + third.count; }
rest :: (first: int, others: ..int) -> int { sum := first; for others sum += it; return sum; }
Box :: struct { by :: (a: float32) -> float32 { return a * 2; } }

add :: (x: $T, y: T) -> T { return x + y; }
filled :: ($N: int) -> [N] int { result: [N] int; for *result it.* = N; return result; }
Pair :: struct(T: Type, N: int) { values: [N] T; }
total :: (pair: Pair($T, $N)) -> T { sum: T; for pair.values sum += it; return sum; }
twice :: (x: $T) -> T { return add(x, x); }
widened :: (x: $T) -> int #modify { if T == u8 T = int; } { return size_of(T); }

// The same call site, once in each instance of `describe`.
kind :: (x: int) -> string { return "int"; }
kind :: (x: string) -> string { return "string"; }
describe :: (x: $T) -> string { return kind(x); }

calls :: () {
    a := by(1);
    b := by("abc");
    c := by(1, 2);
    d := named(third="yz", first=1);
    e := named(2);
    f := rest(1, 2, 3);
    g := rest(1);
    h := rest(1, ..int.[4, 5]);
    i := Box.by(1.5);
    j := add(1, 2);
    k := add(1.5, 2.25);
    l := filled(3);
    pair: Pair(int, 2);
    pair.values = .[5, 6];
    m := total(pair);
    n := twice(21);
    o := widened(cast(u8) 1);
    p := describe(1);
    q := describe("s");
}

check :: () {
    assert(by(1) == 1 && by("abc") == 3 && by(1, 2) == 3);
    assert(named(third="yz", first=1) == 122 && named(2) == 221);
    assert(rest(1, 2, 3) == 6 && rest(1) == 1 && rest(1, ..int.[4, 5]) == 10);
    assert(Box.by(1.5) == 3);
    assert(add(1, 2) == 3 && add(1.5, 2.25) == 3.75);
    three := filled(3);
    assert(three.count == 3 && three[2] == 3);
    pair: Pair(int, 2);
    pair.values = .[5, 6];
    assert(total(pair) == 11);
    assert(twice(4) == 8 && widened(cast(u8) 1) == 8 && widened(cast(u16) 1) == 2);
    assert(describe(1) == "int" && describe("s") == "string");
}
#run check();

main :: () { check(); }
JAI

// The name of the procedure a call goes to.
callee_name :: (call: *Code_Procedure_Call) -> string {
    target := call.resolved_procedure_expression;

    if target {
        if target.kind == .PROCEDURE_HEADER return (cast(*Code_Procedure_Header) target).name;
        if target.kind == .IDENT return (cast(*Code_Ident) target).name;
    }

    return "(unresolved)";
}

// The call that initializes the local `name` of `calls`.
call_of :: (body: Typechecked(Code_Procedure_Body), name: string) -> *Code_Procedure_Call {
    value := local_named(body, name).expression;

    assert(value.kind == .PROCEDURE_CALL, "% is initialized by %", name, value.kind);

    return cast(*Code_Procedure_Call) value;
}

literals :: (values: [] *Code_Node) -> string {
    builder: String_Builder;

    for values {
        if it_index append(*builder, " ");

        if it.kind != .LITERAL {
            print_to_builder(*builder, "%", it.kind);
            continue;
        }

        literal := cast(*Code_Literal) it;

        if literal.value_type == .STRING print_to_builder(*builder, "\"%\"", literal._string);
        else if literal.value_type == .NUMBER && literal.value_flags & .FLOAT print_to_builder(*builder, "%", literal._float64);
        else if literal.value_type == .NUMBER print_to_builder(*builder, "%", literal._s64);
        else print_to_builder(*builder, "%", literal.value_type);
    }

    return builder_to_string(*builder);
}

written :: (call: *Code_Procedure_Call) -> string {
    values: [..] *Code_Node;
    builder: String_Builder;

    for call.arguments_unsorted {
        if it.name print_to_builder(*builder, "%=", it.name.name);

        values.count = 0;
        array_add(*values, it.expression);
        text := literals(values);

        defer free(text);

        print_to_builder(*builder, "%;", text);
    }

    return builder_to_string(*builder);
}

check_calls :: () {
    program := build_and_collect("calls", SOURCE);

    assert(program.ok, "the program builds and its own checks hold");

    body := body_named(program, "calls");

    // Overloads by type and by count: each call lists the three candidates. The procedure a call by
    // type resolves to is checked on its own.
    for string.["a", "b", "c"] {
        call := call_of(body, it);

        assert(callee_name(call) == "by" && call.overloads && (call.overloads.*).count == 3, "%: % with overloads", it, callee_name(call));
    }

    parameter_types :: (call: *Code_Procedure_Call) -> string {
        header := cast(*Code_Procedure_Header) call.resolved_procedure_expression;

        return type_text(header.type);
    }

    assert(parameter_types(call_of(body, "a")) == "procedure (s64) -> s64");
    assert(parameter_types(call_of(body, "c")) == "procedure (s64, s64) -> s64");

    // Names and defaults: the arguments as written, then one per parameter in the procedure's order.
    d := call_of(body, "d");
    e := call_of(body, "e");

    assert(!d.overloads, "a name with one procedure has no overload list");
    assert(written(d) == "third=\"yz\";first=1;", "%", written(d));
    assert(literals(d.arguments_sorted) == "1 20 \"yz\"", "%", literals(d.arguments_sorted));
    assert(written(e) == "2;" && literals(e.arguments_sorted) == "2 20 \"x\"", "%", literals(e.arguments_sorted));

    // Varargs: the values of the variadic parameter are one node.
    assert(literals(call_of(body, "f").arguments_sorted) == "1 MAKE_VARARGS");
    assert(call_of(body, "f").arguments_unsorted.count == 3);
    assert(call_of(body, "g").arguments_unsorted.count == 1 && call_of(body, "g").arguments_sorted.count == 2);

    h := call_of(body, "h");

    assert((h.arguments_unsorted[1].expression.node_flags & .EXPRESSION_IS_SPREAD) != 0, "`..values` is marked as spread");

    // A procedure of a struct's namespace: the call has the result type of that procedure. Which
    // procedure it names is checked on its own.
    assert(call_of(body, "i").type == type_info(float32));

    // Polymorphs: each call goes to the instance for its types.
    assert(callee_name(call_of(body, "j")) == "add" && callee_name(call_of(body, "k")) == "add");
    assert(parameter_types(call_of(body, "j")) == "procedure (s64, s64) -> s64");
    assert(parameter_types(call_of(body, "k")) == "procedure (float32, float32) -> float32");
    assert(type_text(call_of(body, "l").type) == "[3] s64");
    assert(call_of(body, "m").type == type_info(s64));
    assert(call_of(body, "n").type == type_info(s64));
    assert(parameter_types(call_of(body, "p")) == "procedure (s64) -> string");
    assert(parameter_types(call_of(body, "q")) == "procedure (string) -> string");
}

#run check_calls();

main :: () {}
