// free_resources leaves a RadixSort empty, so it can sort again like a new one.

#import "Basic";
#import "RadixSort";

main :: () {
    r: RadixSort;
    v: [4] u32 = .[4, 3, 2, 1];

    sort(*r, v.data, 4);
    free_resources(*r); // frees the rank buffers
    w: [6] u32 = .[9, 1, 8, 2, 7, 3];

    sort(*r, w.data, 6); // allocates fresh buffers
    for 0..5 print("% ", w[r.ranks[it]]);

    print("\n");
    for 1..5 assert(w[r.ranks[it - 1]] <= w[r.ranks[it]]);

    print("ok\n");
}
