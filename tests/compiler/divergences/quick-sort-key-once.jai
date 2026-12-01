// quick_sort by a key computes each element's key once, not once per comparison.

#import "Basic";
#import "Sort";

calls := 0;

key :: (x: int) -> int {
    calls += 1;
    return -x;
}

main :: () {
    values: [100] int;
    for *values it.* = (it_index * 37) % 100;

    quick_sort(values, key);
    print("key calls for 100 elements = % (want 100)\n", calls);
    sorted := true;
    for 1..values.count - 1 if values[it - 1] < values[it] sorted = false;

    print("sorted by descending value: % (want true)\n", sorted);
    assert(sorted);
    assert(calls == 100);
    print("ok\n");
}
