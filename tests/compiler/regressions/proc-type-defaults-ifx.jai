#import "Basic";

find_a :: (s: string, sub: string, start_index := 0) -> s64 {
    return start_index + 100;
}

find_b :: (s: string, sub: string, start_index := 0) -> s64 {
    return start_index + 200;
}

find_b :: (s: string, sub: u8) -> s64 {
    return -1;
}

main :: () {
    whole := true;
    g: (s: string, substring: string, start_index := 0) -> s64;
    g = ifx whole then find_b else find_a;
    assert(g("x", "y", start_index = 4) == 204);
    whole = false;
    g = ifx whole then find_b else find_a;
    assert(g("x", "y", 1) == 101);
    assert(g("x", "y") == 100);
    assert(g(substring = "y", s = "x", start_index = 2) == 102);
    print("ok\n");
}
// Cites: [@jblow-2017-01-31-game-engine-programming-console-commands-cool, 1:47:55], [@jblow-2015-09-28-livestream-asynchronous-ogg-decompression-adpcm, 2:38:24]
