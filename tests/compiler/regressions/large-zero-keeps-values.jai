// Zeroing a large struct calls `memset`, which must not lose the values computed before it.
#import "Basic";

Big :: struct {
    x: int;
    pad: [600] u8;
}

base := 1;

// The hidden pointer to a large result is live while the local it is made in is zeroed.
make :: () -> Big {
    result: Big;
    result.x = base;
    return result;
}

main :: () {
    r := (base + 1) + ((base + 2) + ((base + 3) + ((base + 4) + ((base + 5) + ((base + 6) + ((base + 7) + ((base + 8) + ((base + 9) + ((base + 10) + Big.{ x = base }.x)))))))));
    assert(r == 66, "%", r);
    assert(make().x == 1);
    print("ok\n");
}
// Ours: jaic-direct's register allocation around the calls it adds
