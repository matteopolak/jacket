// test: compile_fail("cast of 65416 to `s16` overflows")
// Original ABI mistake must remain a checked-cast error outside the decoder.
#import "Basic";

// Compile-time code checks its casts in every build; a release build leaves the check out of the program it writes.
narrowed :: (encoded: u64) -> s16 {
    return cast(s16) encoded;
}

#run narrowed(65416);

main :: () {}

// Ours: how jaic words a checked-cast failure
