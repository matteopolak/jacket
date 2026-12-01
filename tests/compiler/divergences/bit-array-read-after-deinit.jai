// After deinit a Bit_Array is empty, so reading it is safe and finds nothing.

#import "Basic";
#import "Bit_Array";

main :: () {
    a := make_bit_array(70);

    deinit(*a); // frees the storage; count drops to 0 with it
    set := 0;
    for 0..a.count - 1 if a[it] set += 1; // reads nothing once the array is empty

    print("set bits after deinit: % (count %)\n", set, a.count);
    assert(a.count == 0);
    print("ok\n");
}
