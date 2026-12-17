// `x: $Name`, where `Name` is already a type, bakes the argument as a `Name` constant, like
// `$x: Name`: an ordinary expression given to `code: $Code` is code, and `count: $int` can
// size an array. A `$T` that names nothing declared is still a type variable, and so is one
// that names a type variable of the procedure it is nested in.
#import "Basic";

repeated :: (count: $int, value: $T) -> [count] T {
    out: [count] T;
    for *out it.* = value;
    return out;
}

tagged :: (prefix: $string, n: int) -> string {
    #assert prefix.count > 0;
    return tprint("%:%", prefix, n);
}

bytes_of :: (kind: $Type) -> int {
    return size_of(kind);
}

text_of :: (code: $Code) -> string #expand {
    return #insert code;
}

described :: (value: $T) -> string {
    inner :: (value: $T) -> string {
        return tprint("%", value);
    }

    return inner(value);
}

main :: () {
    three := repeated(3, 7);

    assert(three.count == 3 && three[2] == 7);
    assert(type_of(three) == [3] int);

    assert(tagged("id", 4) == "id:4");
    assert(bytes_of(u16) == 2);

    n := 5;

    assert(text_of(tprint("n=%", n)) == "n=5");
    assert(described(n) == "5");
    print("ok\n");
}
// Cites: [@judah-2024-04-22-jai-w-judah-003-modify, 0:18:37], [@judah-2024-04-22-jai-w-judah-003-modify, 0:17:59]
