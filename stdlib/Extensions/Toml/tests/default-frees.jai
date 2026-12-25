// Ours: a string, array or tree a field declares as its default is never freed, whether the document
// is accepted or refused, and everything the decoder allocated is. A tracking allocator counts the
// blocks left after each free.
//
//     jaic stdlib/Extensions/Toml/tests/default-frees.jai -interp

#import "Basic";
#import "Extensions/Toml";
CT :: #import "Extensions/Testing";

Fixed :: struct @toml(default) {
    names: [2] string = .["a", "b"];
    n: int;
}

Required :: struct {
    names: [2] string = .["a", "b"];
    @toml(default) n: int;
}

Inner :: struct @toml(default) {
    name := "guest";
}

Elements :: struct @toml(default) {
    inners: [2] Inner = .[.{ name = "x" }, .{ name = "y" }];
    n: int;
}

Tree :: struct @toml(default) {
    extra: Toml_Value = .{ kind = .STRING, text = "literal" };
    n: int;
}

// Frees what `text` decoded to, and what a refused document left behind.
round :: ($T: Type, text: string, accepted: bool, loc := #caller_location) {
    tally: CT.Tally;
    kind: Toml_Error_Kind;

    {
        push_allocator(CT.tally_proc, *tally);

        value, error := from_toml(T, text);

        kind = error.kind;

        if error.kind == .NONE {
            free_toml(*value);
            free_toml(*value);
        }
    }

    assert((kind == .NONE) == accepted, "% at line %: %", text, loc.line_number, kind);
    assert(tally.outstanding == 0, "% at line %: % blocks left", text, loc.line_number, tally.outstanding);
}

main :: () {
    round(Fixed, "n = 1\n", true);
    round(Fixed, "names = ['x', 'y']\n", true);
    round(Fixed, "names = ['x', 'y']\nn = false\n", false);
    round(Required, "n = 'x'\n", false);
    round(Required, "names = ['x']\n", false);

    round(Elements, "inners = [{}, {name = 'set'}]\n", true);
    round(Elements, "inners = [{}, {name = 1}]\n", false);
    round(Elements, "[[inners]]\nname = 'set'\n[[inners]]\n", true);
    round(Elements, "[[inners]]\n[[inners]]\nname = 1\n", false);

    round(Tree, "n = 1\n", true);
    round(Tree, "extra = [1, 'two']\n", true);
    round(Tree, "extra = [1, 'two']\nn = 'x'\n", false);

    print("ok\n");
}

//= exit 0
