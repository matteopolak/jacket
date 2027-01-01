// Unusual programs that should work, and what a metaprogram reads of them.
// Cites: [@jblow-stream-2019-10-01-compiler-demo-macros-iteration, 1:02:25]
#import "Basic";
#import "Compiler";
#import "String";

#load "support/introspection.jai";

SOURCE :: #string JAI
#import "Basic";

// Two modules that declare the same names.
A :: #import,string "value :: () -> int { return 1; } Thing :: struct { a: int; }";
B :: #import,string "value :: () -> int { return 2; } Thing :: struct { b: float; }";

#load "support/introspection_empty.jai";
#if true { #load "support/introspection_conditional.jai"; }

nothing :: () {}

// A macro that calls itself, with a limit.
sum_to :: ($N: int) -> int #expand {
    #if N <= 0 return 0;
    else return N + sum_to(N - 1);
}

// Only code added by `#insert` uses this polymorph.
only_inserted :: (x: $T) -> T { return x; }

// A procedure local to a polymorph's body.
outer :: (x: $T) -> T {
    helper :: (y: T) -> T { return y + y; }
    return helper(x);
}

// A struct with procedures that refer to it, and a type that refers to itself through a pointer.
Node :: struct {
    value: int;
    next: *Node;

    total :: (node: *Node) -> int {
        sum := 0;

        while node {
            sum += node.value;
            node = node.next;
        }

        return sum;
    }

    Child :: struct { parent: *Node; }
}

calls :: () -> int {
    // Declared after this use.
    a := later();

    {
        y := 1;

        {
            y := "inner";
            z := y;
        }

        w := y;
    }

    s := sum_to(3);
    #insert "b := only_inserted(2.5);";
    o := outer(3);
    first, second: Node;
    first.value = 4;
    second.value = 5;
    first.next = *second;
    t := Node.total(*first);
    v := A.value() + B.value() * 10;
    αβγ := "ünïcode"; after := αβγ;
    here := #string DONE
αβγ
DONE;
    following := 1;
    parens := ((((((((((((((((((((((((((((((((((((((((1 + 1))))))))))))))))))))))))))))))))))))))));
    if true { if true { if true { if true { if true { if true { if true { if true { if true { if true { if true { if true { deep := 1; } } } } } } } } } } } }
    l := loaded_if();
    nothing();

    assert(after == "ünïcode" && here == "αβγ\n" && parens == 2);

    return a + s + cast(int) b + o + t + v + following + l;
}

later :: () -> int { return 5; }

#assert #run calls() == 5 + 6 + 2 + 6 + 9 + 21 + 1 + 11;

main :: () { calls(); }
JAI

check_strange :: () {
    program := build_and_collect("strange", SOURCE);

    assert(program.ok, "the program builds and its own checks hold");

    body := body_named(program, "calls");

    // Shadowed names resolve to the declaration that is in scope.
    resolved: String_Builder;

    for body.subexpressions {
        if it.kind != .IDENT continue;

        ident := cast(*Code_Ident) it;

        if ident.name == "y" print_to_builder(*resolved, "%;", type_text(ident.resolved_declaration.expression.type));
    }

    assert(builder_to_string(*resolved) == "string;s64;");

    // A name declared after its use resolves to its declaration.
    later_call := cast(*Code_Procedure_Call) local_named(body, "a").expression;

    assert((cast(*Code_Ident) later_call.procedure_expression).resolved_declaration.name == "later");

    // The instance of the polymorph that only inserted code asked for, and the local procedure.
    instances: String_Builder;

    for program.bodies {
        header := it.expression.header;

        if header.name == "only_inserted" print_to_builder(*instances, "% from %;", type_text(header.type), header.polymorph_source_header.name);
        if header.name == "helper" print_to_builder(*instances, "helper %;", type_text(header.type));
    }

    got := builder_to_string(*instances);

    assert(contains(got, "procedure (float32) -> float32 from only_inserted;"), "%", got);
    assert(contains(got, "helper procedure (s64) -> s64;"), "%", got);

    // Names that are not ASCII, and the lines after a here-string.
    assert(local_named(body, "αβγ").l0 == local_named(body, "after").l0);
    assert(local_named(body, "following").l0 == local_named(body, "here").l0 + 3);
    assert(local_named(body, "deep").type == type_info(s64));

    // The struct that points to itself, and the two modules' structs with the same name.
    node := struct_named(program, "Node");
    next := node.defined_type.members[1].type;

    assert(next.type == .POINTER && (cast(*Type_Info_Pointer) next).pointer_to == cast(*Type_Info) node.defined_type);

    things := 0;

    for program.structs if it.expression.defined_type.name == "Thing" things += 1;

    assert(things == 2);
    body_named(program, "nothing");
}

#run check_strange();

// `code_of` of a lambda, of a macro, of an empty procedure and of a polymorph whose body has an error
// that no call asks for. The body is on the header only if it has been compiled (syntax-trees.md,
// "Getting syntax trees"), so only the signature is checked.
lambda :: (x: int) -> int {
    return x + 1;
};

macro :: (x: int) -> int #expand {
    return x;
}

empty :: () {}

broken :: (x: $T) {
    undefined_thing();
}

header_of :: (code: Code) -> string {
    root := compiler_get_nodes(code);

    assert(root.kind == .PROCEDURE_HEADER, "%", root.kind);

    header := cast(*Code_Procedure_Header) root;

    return sprint("%", header.arguments.count);
}

#run {
    assert(header_of(code_of(lambda)) == "1", "%", header_of(code_of(lambda)));
    assert(header_of(code_of(macro)) == "1", "%", header_of(code_of(macro)));
    assert(header_of(code_of(empty)) == "0", "%", header_of(code_of(empty)));
    assert(header_of(code_of(broken)) == "1", "%", header_of(code_of(broken)));
}

main :: () {}
