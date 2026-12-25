// Ours: a finite number too large for a float32 field is a `.RANGE` error, wherever the field
// stands, as `from_json` refuses it. `inf` and `nan` are values the text asks for.
//
//     jaic stdlib/Extensions/Toml/tests/float-range.jai -interp

#import "Basic";
#import "Extensions/Toml";

Single :: struct @toml(default) {
    x: float32;
    list: [..] float32;
    pointer: *float32;
    wide: float64;
}

main :: () {
    for string.["x = 1e300\n", "x = -3.5e38\n", "list = [1.0, 1e39]\n", "pointer = 1e39\n"] {
        value, error := from_toml(Single, it);

        assert(error.kind == .RANGE, "%: % %", it, error.kind, value.x);
    }

    value, error := from_toml(Single, "x = 3.4028234e38\nlist = [inf, -inf, nan, 1e-60, 100]\nwide = 1e300\n");

    assert(error.kind == .NONE, error.message);
    assert(value.x == 0h7f7f_ffff && value.wide == 1.0e300, "% %", value.x, value.wide);
    assert(value.list.count == 5 && value.list[0] > value.x && value.list[1] < -value.x && value.list[2] != value.list[2] && value.list[4] == 100, "%", value.list);
    free_toml(*value);

    print("ok\n");
}

//= exit 0
