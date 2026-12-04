// A font file read into memory with FreeType. `load_font` makes these for you.
// Sources: [@jblow-2018-02-05-super-stream-sunday-more-compiler-debugging, 1:44:01]
Loaded_Font :: struct {
    name: string;
    face: FT_Face;
    data: [] u8;
}
