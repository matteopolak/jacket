// The check on element storage a container gets from an allocator, which promises 16 bytes: the
// compiler counts on the type's own alignment. A macro, so `assert` is the caller's and this file
// imports nothing. `always` checks a type of any alignment.
check_element_alignment :: (memory: *$T, $always := false) #expand {
    #if always || align_of(T) > 16 `assert(cast(u64) memory % align_of(T) == 0, "the allocator returned storage for % that is not % byte aligned; use one that aligns that far, such as a Pool with that `alignment`", T, align_of(T));
}
