// utf8_iter decodes strictly in both directions: going backwards it meets the stray 0x80 first and
// stops.

#import "Basic";
#import "Unicode";

main :: () {
    bytes: [3] u8 = .[#char "a", #char "b", 0x80]; // a continuation byte with no lead byte
    s: string;
    s.data = bytes.data;
    s.count = 3;
    n := 0;

    for <: utf8_iter s {
        print("yielded %\n", it);
        n += 1;
    }

    print("count = % (want 0)\n", n);
    assert(n == 0); // stopped before yielding anything
    print("ok\n");
}
