// Ours: a string a fixed array declares as its default is never freed, whether the document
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

// Frees what `text` decoded to, and what a refused document left behind.
round :: ($T: Type, text: string, accepted: bool, loc := #caller_location) {
    tally: CT.Tally;
    kind: Json_Error_Kind;

    {
        push_allocator(CT.tally_proc, *tally);

        value, error := from_json(T, text);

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

    print("ok\n");
}

//= exit 0
