first_set :: (x: u64) -> s64 {
    #if CPU == .X64 {
        n: s64;

        #asm {
            bsf.q n, x;
        }

        return n;
    } else {
        for 0..63 if x & (cast(u64) 1 << it) return it;
        return -1;
    }
}

// Only compile time runs this block, on any machine.
count :: () -> s64 {
    n: s64;
    #asm { mov n, 3; }
    return n;
}

COUNT :: #run count();

main :: () {
    first_set(8);
    #assert COUNT == 3;
}
