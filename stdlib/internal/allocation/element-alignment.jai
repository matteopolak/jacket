// The check on element storage a container gets from an allocator, which promises 16 bytes: the
// compiler counts on the type's own alignment. A macro, so `assert` is the caller's and this file
// imports nothing. A type the promise covers is not checked: the message names the type, and a name puts the type's whole
// description into the program.
check_element_alignment :: (memory: *$T) #expand {
    #if align_of(T) > 16 {
        `assert(cast(u64) memory % align_of(T) == 0, "the allocator returned storage for % that is not % byte aligned; use one that aligns that far, such as a Pool with that `alignment`", T, align_of(T));
    }
}
