// Returns whether `i` is a member of `set`; a negative or out-of-range `i` gives `false`.
// Sources: [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 3:19:12], [@jblow-stream-rescuing-sidney-coleman-from-purgatory-3, 0:21:50], [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 3:45:04]
is_set :: (set: Word_Bit_Set, i: int) -> bool {
    if i < 0 || i / Word_Bit_Set.WORD_BITS >= set.words.count return false;
    return (set.words[i / Word_Bit_Set.WORD_BITS] & ((cast(u32) 1) << (i % Word_Bit_Set.WORD_BITS))) != 0;
}

#scope_file
#import "internal/debug-info-model";
