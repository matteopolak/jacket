// Written by hand beside the generated declarations.

#if OS == .ANDROID {
    // The value [mmap] returns on failure. The Android header spells it with a function-like macro, which the
    // generator does not expand.
    // Sources: [@lucidvisionsnet/wayland-xkb-bindings-jai, example.jai:61]
    MAP_FAILED :: cast,trunc(*void) -1;
}
