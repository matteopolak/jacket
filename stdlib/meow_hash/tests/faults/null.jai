// test: should_fail("MeowHash invalid source/length")
// test: only(.X64, reason = "meow_hash needs an x64 CPU")
M :: #import "meow_hash";

main :: () {
    #asm { pxor value:, value; }
    M.MeowHash(M.MeowDefaultSeed, 1, null, value);
}

//= stdout
//= stderr
