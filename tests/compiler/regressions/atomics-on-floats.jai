// `compare_and_swap` on floats compares and stores their bits.
#import "Basic";

main :: () {
    f: float32 = 1.5;
    swapped, old := compare_and_swap(*f, 1.5, 2.5);

    assert(swapped && old == 1.5 && f == 2.5, "% % %", swapped, old, f);

    swapped, old = compare_and_swap(*f, 1.5, 3.5);
    assert(!swapped && old == 2.5 && f == 2.5, "% % %", swapped, old, f);

    d: float64 = 1.5;
    swapped64, old64 := compare_and_swap(*d, 1.5, 2.5);

    assert(swapped64 && old64 == 1.5 && d == 2.5, "% % %", swapped64, old64, d);

    // Bits, not values: -0 is not the 0 it equals.
    zero: float32 = 0.0;

    swapped, old = compare_and_swap(*zero, -0.0, 1.0);
    assert(!swapped && zero == 0.0, "% % %", swapped, old, zero);

    swapped64, old64 = compare_and_swap(*d, 1.5, 3.5);
    assert(!swapped64 && old64 == 2.5 && d == 2.5, "% % %", swapped64, old64, d);

    i := 4;
    done, before := compare_and_swap(*i, 4, 5);

    assert(done && before == 4 && i == 5);
    done, before = compare_and_swap(*i, 4, 6);
    assert(!done && before == 5 && i == 5);

    print("ok\n");
}
// Ours: jaic's atomic intrinsics on float pointees
