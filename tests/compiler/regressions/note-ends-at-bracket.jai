// A note's text ends at whitespace, at `,` or `;`, or at a closing bracket its own text did not
// open, so `@deprecated)` closes a parameter list. A `(`, `[` or `{` in the text starts a group
// that runs to its closer, spaces included. Ordinary notes reach metaprograms unchanged.
#import "Basic";

make :: ($T: Type, $x := true @deprecated) -> *T {
    return null;
}

pair :: (a: s64 @first, b: s64 @second) -> s64 {
    return a + b;
}

S :: struct {
    a: s64; @deprecated
    b: s64; @note(hello world)
    c: s64; @a([x] {y})
    d: s64; @Sill:NoStorage @k=v @x.y @range(1,64)
}

main :: () {
    assert(make(s64) == null);
    assert(pair(1, 2) == 3);

    info := cast(*Type_Info_Struct) type_info(S);

    assert(info.members[0].notes.count == 1);
    assert(info.members[0].notes[0] == "deprecated");
    assert(info.members[1].notes[0] == "note(hello world)");
    assert(info.members[2].notes[0] == "a([x] {y})");

    plain := info.members[3].notes;

    assert(plain.count == 4);
    assert(plain[0] == "Sill:NoStorage");
    assert(plain[1] == "k=v");
    assert(plain[2] == "x.y");
    assert(plain[3] == "range(1,64)");
    print("ok\n");
}
