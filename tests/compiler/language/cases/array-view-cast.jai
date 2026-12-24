// A fixed array has no header for a view of another element type to read.
// Ours: that jaic refuses a view cast it cannot make.
main :: () {
    words: [4] u32;
    bytes := cast([] u8) words;
}
