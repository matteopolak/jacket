// Written by hand beside the generated declarations: the offset and size types, which the library gives the same width
// on every system the headers are read for.

// A file size or offset in bytes: 64 bits wide on every system.
// Sources: [@spec-macos-sdk-sys-types-off-t-h, off_t]
off_t :: s64;

#if ARCHITECTURE != .ARM && ARCHITECTURE != .X86 {
    // The unsigned type of an object size, as large as a pointer.
    // Sources: [@spec-macos-sdk-sys-types-size-t-h, size_t]
    size_t :: u64;
    // The signed counterpart of `size_t`: a byte count that is negative on error.
    // Sources: [@spec-macos-sdk-sys-types-ssize-t-h, ssize_t]
    ssize_t :: s64;
} else {
    // The unsigned type of an object size, as large as a pointer.
    // Sources: [@spec-macos-sdk-sys-types-size-t-h, size_t]
    size_t :: u32;
    // The signed counterpart of `size_t`: a byte count that is negative on error.
    // Sources: [@spec-macos-sdk-sys-types-ssize-t-h, ssize_t]
    ssize_t :: s32;
}
