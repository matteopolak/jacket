// A search builds the matcher's tables as it needs them. They belong to the regex, whatever allocator the call that
// happened to need them runs with: giving that call temporary storage must not put them there.
#import "Basic";
Regex :: #import "Extensions/Regex";

// Overwrites whatever a call left in temporary storage.
reuse_temporary_storage :: () {
    reset_temporary_storage();

    for 1..64 memset(alloc(1024,, temp), 0xFF, 1024);

    reset_temporary_storage();
}

// Too many states to build at compile time, so the first call builds the engine and later ones find it again.
Words :: Regex.Static("(?<first>\\w+)\\s+\\w+@\\w+");

static_pattern :: () {
    for 1..3 {
        result := Regex.replace_all(Words, "-- héllo wörld@ünï --", "<$first>",, temp);

        assert(result == "-- <héllo> --", "%", result);
        reuse_temporary_storage();
    }
}

compiled_pattern :: () {
    re, error := Regex.compile("(\\w+)\\s+\\w+@\\w+");

    assert(error.kind == .NONE);

    for 1..3 {
        result := Regex.replace_all(*re, "-- héllo wörld@ünï --", "<$1>",, temp);

        assert(result == "-- <héllo> --", "%", result);
        reuse_temporary_storage();
    }

    Regex.free(*re);
}

main :: () {
    static_pattern();
    compiled_pattern();
    print("ok\n");
}

// Ours: whose allocator the matcher's tables come from
//= stdout
//| ok
