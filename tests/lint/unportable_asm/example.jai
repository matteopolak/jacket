first_set :: (x: u64) -> s64 {
    n: s64;

    #asm {
        bsf.q n, x;
    }

    return n;
}

main :: () {
    first_set(8);
}
