// A loop that names the index, `for x, k: ...`, needs an iterator that declares `it_index`.
#import "Basic";

Count :: struct {
    limit: int;
}

for_expansion :: (count: *Count, body: Code, flags: For_Flags) #expand {
    for i: 0..count.limit - 1 {
        `it := i;
        #insert body;
    }
}

main :: () {
    total := 0;
    count: Count;
    count.limit = 3;
    for x, k: count total += x + k;

    print("%\n", total);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "the iterator declares no `it_index` for `k` to name"
// Cites: [@jblow-stream-2019-09-04-compiler-pro-gramming, 2:40:06], [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 2:37:19]
