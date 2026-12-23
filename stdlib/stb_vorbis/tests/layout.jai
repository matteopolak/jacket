// test: skip_on(.WASM, reason = "links a native C library that has no wasm build")
// Ours: the stb_vorbis declarations are read for the CPU the program is built for, so a record that holds pointers is as wide as they are.
#import "Basic";
#import "stb_vorbis";

main :: () {
    pointer := size_of(*u8);

    assert(size_of(stb_vorbis_alloc) == 2 * pointer, "stb_vorbis_alloc is % bytes", size_of(stb_vorbis_alloc));
    assert(size_of(stb_vorbis_info) == 24, "stb_vorbis_info is % bytes", size_of(stb_vorbis_info));
    assert(size_of(stb_vorbis_comment) == 3 * pointer, "stb_vorbis_comment is % bytes", size_of(stb_vorbis_comment));
    assert(offset_of(stb_vorbis_comment, "comment_list") == 2 * pointer, "comment_list is at %", offset_of(stb_vorbis_comment, "comment_list"));

    // Bytes that are no Ogg stream are refused, not opened.
    junk := u8.[1, 2, 3, 4, 5, 6, 7, 8];
    error: s32;
    stream := stb_vorbis_open_memory(junk.data, cast(s32) junk.count, *error, null);

    assert(stream == null && error != 0, "junk was opened as a Vorbis stream");
}

//= exit 0
