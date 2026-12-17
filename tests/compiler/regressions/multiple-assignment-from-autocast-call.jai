// Cites: [@anna-cherno/raylib-platformer, source/file.jai:64]
// `xx` in front of a call that returns several values casts each value to its target.
#import "Basic";

Parsed :: struct {
    tile: s32;
}

parse :: () -> s64, bool {
    return 7, true;
}

main :: () {
    parsed: Parsed;
    found: bool;

    parsed.tile, found = xx parse();
    assert(parsed.tile == 7 && found);
    print("ok\n");
}
