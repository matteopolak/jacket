// Random arrays of every size and key type, checked against an insertion sort that keeps equal keys in input order.
#import "Basic";
#import "PCG";
R :: #import "Extensions/Radix_Sort";

state: u64;

// The order a stable comparison sort gives.
plain_order :: (keys: [] $T) -> [] u32 {
    order := NewArray(keys.count, u32);

    for i: 0..keys.count - 1 {
        at := i;

        while at > 0 && keys[order[at - 1]] > keys[i] {
            order[at] = order[at - 1];
            at -= 1;
        }

        order[at] = cast(u32) i;
    }

    return order;
}

// `narrow` draws from a few values, so that there are many equal keys and bytes that every key shares.
random_key :: ($T: Type, narrow: bool) -> T {
    bits := ((cast(u64) random_get(*state)) << 32) | random_get(*state);

    if narrow bits %= 5;

    #if T == float32 || T == float64 {
        value := cast(T) (cast,trunc(s32) bits);

        return ifx narrow then value - 2 else value / 1024;
    } else {
        return cast,trunc(T) bits;
    }
}

check :: ($T: Type) {
    for count: 0..300 {
        keys := NewArray(count, T);

        for *keys it.* = random_key(T, (count & 1) == 0);

        expected := plain_order(keys);
        order := R.sorted_order(keys);

        for expected assert(order[it_index] == it, tprint("order of % keys of %", count, T));

        moved := NewArray(count, T);

        for keys moved[it_index] = it;

        R.reorder(moved, order);

        for expected assert(moved[it_index] == keys[it], tprint("reorder of % keys of %", count, T));

        R.sort(keys);

        for moved assert(keys[it_index] == it, tprint("sort of % keys of %", count, T));

        array_free(keys);
        array_free(moved);
        array_free(expected);
        array_free(order);
        reset_temporary_storage();
    }
}

main :: () {
    random_seed(*state, 2024);

    check(u8);
    check(u16);
    check(u32);
    check(u64);
    check(s8);
    check(s16);
    check(s32);
    check(s64);
    check(float32);
    check(float64);
    print("ok\n");
}

// Ours: Extensions/Radix_Sort is Jacket's own API.
//= stdout
//| ok
//= stderr
