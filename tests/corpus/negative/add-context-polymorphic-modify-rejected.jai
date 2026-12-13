// A `#modify` that rejects the arguments of a polymorphic struct used by an `#add_context` pointer
// is reported once `Context` is complete.
Buffer :: struct($N: int)
#modify {
    if N > 4 then return false, "too large";
    return true;
} {
    values: [N] int;
}

#add_context buffer: *Buffer(9);

main :: () {}
