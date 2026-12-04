// Returns the number of members of `set`.
cardinality :: (set: Int_Set) -> u64 {
    count: u64;

    for word: set.words {
        remaining := word;
        while remaining != 0 {
            remaining &= remaining - 1;
            count += 1;
        }
    }

    return count;
}

// Returns whether `i` is a member of `set`; a negative or out-of-range `i` gives `false`.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 3:19:12], [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 3:45:04], [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:42:42]
is_set :: (set: Int_Set, i: int) -> bool {
    if i < 0 || i / Int_Set.BPW >= set.words.count return false;
    return (set.words[i / Int_Set.BPW] & ((cast(u32) 1) << (i % Int_Set.BPW))) != 0;
}
