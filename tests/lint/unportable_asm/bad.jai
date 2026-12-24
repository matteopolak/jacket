// Built for x86-64, where both blocks compile: a build for arm64 stops at them.
first_set :: (x: u64) -> s64 {
    n: s64;

    #asm {
        bsf.q n, x;
    }

    return n;
}

// The guard is about the system, which does not say which CPU it is.
uncalled :: () {
    n: s64;

    #if OS != .WASM {
        #asm { mov n, 1; }
    }
}

main :: () {
    first_set(8);
}
