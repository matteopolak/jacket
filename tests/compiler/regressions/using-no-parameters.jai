// `using,no_parameters` brings in a struct's members without its parameters, on a variable and
// on a member, and a metaprogram reads the modifier from `Code_Using`.
// Ours: docs/spec/extensions/metaprogram-extensions.md, "Record members".
#import "Basic";
#import "Compiler";
#import "String";
Print :: #import "Program_Print";

#load "support/introspection.jai";

Buffer :: struct(N: int) {
    KIND :: 7;
    count: int;
}

Holder :: struct {
    using,no_parameters buffer: Buffer(3);
}

N :: 100;

SOURCE :: #string JAI
Buffer :: struct (N: int) { count: int; }
main :: () {
    buffer: Buffer(3);
    using,no_parameters buffer;
}
JAI

check :: () {
    program := build_and_collect("no parameters", SOURCE);

    assert(program.ok);
    seen := false;

    for nodes_of_kind(body_named(program, "main"), .USING) {
        use := cast(*Code_Using) it;

        assert(use.no_parameters);
        assert(use.filter_type == .NONE);
        builder: String_Builder;

        assert(Print.print_expression(*builder, use));
        text := builder_to_string(*builder);

        assert(begins_with(text, "using,no_parameters "), "%", text);
        seen = true;
    }

    assert(seen);
}

#run check();

main :: () {
    buffer: Buffer(3);
    buffer.count = 5;

    {
        using,no_parameters buffer;
        assert(N == 100);
        assert(KIND == 7 && count == 5);
    }

    {
        using buffer;
        assert(count == 5);
    }

    holder: Holder;
    holder.count = 2;
    assert(holder.KIND == 7 && holder.count == 2);
    print("ok\n");
}
