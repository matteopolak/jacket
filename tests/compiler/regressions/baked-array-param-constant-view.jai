// A baked `$xs: [$N] T` takes `$N` from the count of a constant array view
// (`xs :: #run make()`).
#import "Basic";

make :: () -> [] int {
    a := NewArray(3, int);
    a[0] = 1;
    a[1] = 2;
    a[2] = 3;

    return a;
}

count_of :: ($xs: [$N] int) -> int {
    return N;
}

main :: () {
    c :: #run make();
    assert(count_of(c) == 3);
}
// Cites: [@jblow-stream-2021-12-10-documenting-continued, 1:52:28], [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 3:18:50]
