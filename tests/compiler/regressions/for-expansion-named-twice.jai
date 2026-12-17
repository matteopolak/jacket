// A for_expansion macro that inserts the loop body twice, used with a named iterator
// (chess-jai's `for :gen_moves mov: chess`, which walks tactical moves, then quiet ones).
#import "Basic";

twice :: (n: int, body: Code, flags: For_Flags) #expand {
    `it := 0;
    `it_index := 0;
    i := 0;
    while i < n {
        it = i;
        it_index = i;
        #insert body;
        i += 1;
    }

    i = 0;
    while i < n {
        it = 10 + i;
        it_index = i;
        #insert body;
        i += 1;
    }
}

main :: () {
    total, indices := 0, 0;

    for: twice value, position: 3 {
        total += value;
        indices += position;
    }

    assert(total == 36);
    assert(indices == 6);
    print("ok\n");
}
// Cites: [@tsoding-daily-2022-06-27-custom-hot-reloading-jai, 1:04:12], [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 1:24:39], [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 4:12:02], [@jblow-stream-2019-09-04-compiler-pro-gramming, 3:03:14]
