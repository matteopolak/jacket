// `#place a;` is deprecated, but it still compiles: the members after it start at `a`'s offset,
// as a member after `#overlay(a)` does.
#import "Basic";

Placed :: struct {
    a: u32;
    b: u32;
    #place a;
    low: u16;
    high: u16;
    tail: u8;
}

Overlaid :: struct {
    a: u32;
    b: u32;
    #overlay(a) low: u16;
}

main :: () {
    assert(offset_of(Placed, "low") == 0);
    assert(offset_of(Placed, "high") == 2);
    assert(offset_of(Placed, "tail") == 4);
    assert(size_of(Placed) == 8);
    assert(offset_of(Overlaid, "low") == offset_of(Placed, "low"));

    p: Placed;
    p.a = 0x0002_0001;
    assert(p.low == 1 && p.high == 2);
}
// Cites: [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 5:28:37]
