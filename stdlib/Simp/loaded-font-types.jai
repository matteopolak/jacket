// A font file read into memory with FreeType. `load_font` makes these for you.
// Sources: [@jblow-stream-2022-01-12-dangerous-nights-crew, 3:02:24], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:47:12], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-ezgdjvmyeh0, 0:28:32]
Loaded_Font :: struct {
    name: string;
    face: FT_Face;
    data: [] u8;
}
