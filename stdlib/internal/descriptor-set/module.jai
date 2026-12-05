// Bounds test for the `fd_set` helpers of Socket.

// Whether `fd` is a bit of `set`: the set is not null and `fd` lies in `0 ..< size_of(T) * 8`.
fits_set :: (fd: s32, set: *$T) -> bool {
    return set != null && fd >= 0 && fd < size_of(T) * 8;
}
