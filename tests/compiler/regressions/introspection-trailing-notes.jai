// Notes after a declaration's closing `}` are notes of the procedure, struct or enum, for
// `code_of`, `type_info` and a metaprogram's messages alike.
// Ours: from the report that `code_of` and `type_info` lose them.
#import "Basic";
#import "Compiler";

#load "support/introspection.jai";

target :: () {} @note
Test :: struct @before {
    a: s64;
} @hello
Poly :: struct(N: int) {
    a: [N] u8;
} @poly
Color :: enum {
    RED;
} @flat

// The same declarations, for a metaprogram to receive.
SOURCE :: #string JAI
target :: () {} @note
Test :: struct @before {
    a: s64;
} @hello
main :: () { target(); t: Test; }
JAI

expect :: (notes: [] string, wanted: [] string, loc := #caller_location) {
    assert(notes.count == wanted.count, "% notes, expected %", notes, wanted, loc = loc);

    for wanted assert(notes[it_index] == it, "note `%`, expected `%`", notes[it_index], it, loc = loc);
}

texts :: (notes: [] *Code_Note) -> [..] string {
    out: [..] string;

    for notes array_add(*out, it.text);

    return out;
}

check_type_info :: () {
    expect((cast(*Type_Info_Struct) type_info(Test)).notes, .["before", "hello"]);
    expect((cast(*Type_Info_Struct) type_info(Poly(2))).notes, .["poly"]);
}

check_code_of :: () {
    header := cast(*Code_Procedure_Header) compiler_get_nodes(code_of(target));

    expect(texts(header.notes), .["note"]);
}

check_messages :: () {
    program := build_and_collect("trailing notes", SOURCE);
    seen := 0;

    for program.headers {
        if it.expression.name != "target" continue;

        expect(texts(it.expression.notes), .["note"]);
        seen += 1;
    }

    for program.structs {
        expect(texts(it.expression.notes), .["before", "hello"]);
        seen += 1;
    }

    for program.declarations {
        declaration := it.expression;

        if declaration.name != "Test" continue;

        expect(texts((cast(*Code_Struct) declaration.expression).notes), .["before", "hello"]);
        seen += 1;
    }

    assert(seen == 3, "% of the three were reported", seen);
}

#run check_type_info();
#run check_code_of();
#run check_messages();

main :: () {
    t: Test;
    c: Color;

    assert(t.a == 0 && cast(int) c == 0);
    target();
}
