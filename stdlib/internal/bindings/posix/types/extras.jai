// Written by hand beside the generated declarations: the offset and size types, which the library gives the same width
// on every system the headers are read for.

off_t :: s64;

#if ARCHITECTURE != .ARM && ARCHITECTURE != .X86 {
    size_t :: u64;
    ssize_t :: s64;
} else {
    size_t :: u32;
    ssize_t :: s32;
}
