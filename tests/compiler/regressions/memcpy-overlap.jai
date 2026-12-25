// The ranges `memcpy` is given may overlap: each byte arrives as it was before the copy.
#import "Basic";

COUNT :: 100_000;

buffer: [COUNT + 1] u8;

check :: (shift_up: bool) {
    for 0..COUNT buffer[it] = cast(u8) (it % 251);

    from, to := buffer.data, buffer.data + 1;
    if !shift_up from, to = to, from;

    memcpy(to, from, COUNT);

    for 0..COUNT - 1 {
        source := ifx shift_up then it else it + 1;
        target := ifx shift_up then it + 1 else it;
        assert(buffer[target] == cast(u8) (source % 251), "% %", target, buffer[target]);
    }
}

main :: () {
    check(true);
    check(false);
    print("ok\n");
}
// Ours: jaic's `memcpy` intrinsic, which every backend implements as `memmove`
