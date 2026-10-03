// The `memcpy` intrinsic is a move on every backend (LLVM `memmove`, the interpreter's `ptr::copy`),
// so overlapping ranges are safe and a copy runs at the machine's speed rather than byte by byte.

// Copies `count` bytes from `source` to `destination`. The two ranges may overlap.
//
// ```jai
// data := u8.[1, 2, 3, 4, 5];
// copy(data.data + 1, data.data, 4); // shift right by one
// assert(data[1] == 1 && data[4] == 4);
// ```
// Sources: [@gabrielmfern/forbear, forbear.jai:189], [@nohenry/jai_os, modules/X86/paging.jai:69], [@quattromusic/6502-simulator, src/code_editor/events.jai:65]
copy :: (destination: *void, source: *void, count: s64) {
    if destination == source || count == 0 return;

    memcpy(destination, source, count);
}
