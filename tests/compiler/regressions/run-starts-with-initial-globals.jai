// Every `#run` starts with the initial value of each global. A `#no_reset` global keeps what
// earlier runs stored.
#import "Basic";

plain := 5;
kept: int #no_reset;
list: [..] int;

step :: () -> int {
    plain += 1;
    kept += 1;
    array_add(*list, plain);
    return plain * 10 + list.count;
}

A :: #run step();
B :: #run step();
C :: #run step();

main :: () {
    assert(A == 61 && B == 61 && C == 61);
    assert(plain == 5 && list.count == 0);
    assert(kept == 3);
    print("ok\n");
}

// Cites: [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:24:24], [@jblow-stream-2020-12-04-compiler-modules-game-making-profiling-happen, 2:35:06]
