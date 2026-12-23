// enum_from_name matches declared names or given spellings, keeps values and says when nothing matches.
#import "Basic";
Text :: #import "Extensions/Text";

Signed :: enum s16 {
    LOW :: -5;
    ALSO_LOW :: -5;
    HIGH :: 300;
}

Wide :: enum u64 {
    TOP :: 0xFFFF_FFFF_FFFF_FFFF;
}

Flags :: enum_flags u8 {
    A;
    B;
}

Empty :: enum {}

check :: () {
    value, found := Text.enum_from_name(Signed, "LOW");

    assert(found && value == .LOW);
    value, found = Text.enum_from_name(Signed, "ALSO_LOW");
    assert(found && value == .LOW);
    value, found = Text.enum_from_name(Signed, "HIGH");
    assert(found && value == .HIGH);

    for string.["high", "HIGH ", "", "HIGHER"] {
        _, found = Text.enum_from_name(Signed, it);
        assert(!found, "%", it);
    }

    wide, ok := Text.enum_from_name(Wide, "TOP");

    assert(ok && wide == .TOP);

    flag, has := Text.enum_from_name(Flags, "B");

    assert(has && flag == .B);

    _, none := Text.enum_from_name(Empty, "x");

    assert(!none);

    spelled := string.["low \"quoted\"", "lower", "high"];

    value, found = Text.enum_from_name(Signed, "low \"quoted\"", spelled);
    assert(found && value == .LOW);
    value, found = Text.enum_from_name(Signed, "high", spelled);
    assert(found && value == .HIGH);
    _, found = Text.enum_from_name(Signed, "HIGH", spelled);
    assert(!found);
}

main :: () {
    check();
    #run check();
    print("ok\n");
}

//= stdout
//| ok
