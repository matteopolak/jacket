// Ours: a string, array or tree a field declares as its default is never freed, whether the document
// is accepted or refused, and everything the decoder allocated is. A tracking allocator counts the
// blocks left after each free.
//
//     jaic stdlib/Extensions/Json/tests/default-frees.jai -interp

#import "Basic";
#import "Extensions/Json";
CT :: #import "Extensions/Testing";

Fixed :: struct @json(default) {
    names: [2] string = .["a", "b"];
    n: int;
}

Required :: struct {
    names: [2] string = .["a", "b"];
}

Inner :: struct @json(default) {
    name := "guest";
}

Outer :: struct @json(default) {
    inner: Inner = .{ name = "other" };
    n: int;
}

Elements :: struct @json(default) {
    inners: [2] Inner = .[.{ name = "x" }, .{ name = "y" }];
    n: int;
}

Middle :: struct @json(default) {
    deeper: Inner;
    n: int;
}

// Only the outer struct knows that `middle.deeper.name` starts as "deep".
Deep :: struct @json(default) {
    middle: Middle = .{ deeper = .{ name = "deep" } };
    n: int;
}

Field :: struct @json(default) {
    nick: Json_Field(string) = .{ state = .SET, value = "anon" };
    n: int;
}

Tree :: struct @json(default) {
    extra: Json_Value = .{ kind = .STRING, text = "literal" };
    n: int;
}

// Frees what `text` decoded to, and what a refused document left behind.
round :: ($T: Type, text: string, accepted: bool, options := Json_Options.{}, loc := #caller_location) {
    tally: CT.Tally;
    kind: Json_Error_Kind;

    {
        push_allocator(CT.tally_proc, *tally);

        value, error := from_json(T, text, options);

        kind = error.kind;

        if error.kind == .NONE {
            free_json(*value);
            free_json(*value);
        }
    }

    assert((kind == .NONE) == accepted, "% at line %: %", text, loc.line_number, kind);
    assert(tally.outstanding == 0, "% at line %: % blocks left", text, loc.line_number, tally.outstanding);
}

main :: () {
    round(Fixed, "{\"n\": 1}", true);
    round(Fixed, "{\"names\": [\"x\", \"y\"]}", true);
    round(Fixed, "{\"names\": [\"x\", \"y\"], \"n\": false}", false);
    round(Required, "{\"names\": [\"x\"]}", false);
    round(Required, "{\"names\": [\"x\", \"y\", \"z\"]}", false);
    round([2] Required, "[{\"names\": [\"x\", \"y\"]}, {\"names\": [1]}]", false);

    round(Outer, "{\"inner\": {}, \"n\": \"x\"}", false);
    round(Outer, "{\"inner\": {\"name\": \"set\"}, \"n\": \"x\"}", false);
    round(Outer, "{\"inner\": {}, \"inner\": {}}", true, .{ duplicate_keys = .LAST });

    round(Elements, "{\"inners\": [{}, {\"name\": 1}]}", false);
    round(Elements, "{\"inners\": [{}]}", false);
    round(Elements, "{\"inners\": [{}, {}], \"n\": \"x\"}", false);
    round(Elements, "{\"inners\": [{}, {\"name\": \"set\"}]}", true);

    round(Deep, "{\"middle\": {\"deeper\": {}, \"n\": \"x\"}}", false);
    round(Deep, "{\"middle\": {\"deeper\": {}}, \"n\": \"x\"}", false);

    round(Field, "{}", true);
    round(Field, "{\"nick\": \"set\"}", true);
    round(Field, "{\"nick\": \"set\", \"n\": \"x\"}", false);
    round(Field, "{\"nick\": null, \"n\": \"x\"}", false);

    round(Tree, "{}", true);
    round(Tree, "{\"extra\": [1, \"two\"]}", true);
    round(Tree, "{\"extra\": [1, \"two\"], \"n\": \"x\"}", false);
    round(Tree, "{\"extra\": 1, \"extra\": \"two\"}", true, .{ duplicate_keys = .LAST });

    // A second duplicate keeps what the struct declared, as if the first had not been there.
    kept, error := from_json(Outer, "{\"inner\": {\"name\": \"set\"}, \"inner\": {}}", .{ duplicate_keys = .LAST });

    assert(error.kind == .NONE && kept.inner.name == "other", "% %", error.kind, kept.inner.name);

    print("ok\n");
}

//= exit 0
