// test: skip_on(.WASM, mode = .INTERP, reason = "the wasm interpreter runs no C library, and HarfBuzz is one")
// Ours: links the pinned HarfBuzz and checks what it reports without a font.
#import "Basic";
#import "harfbuzz";
#import "Extensions/Testing";

// The library is the pinned release.
reports_the_pinned_version :: () {
    expect(hb_version_atleast(15, 2, 0) != 0);
    expect(to_string(hb_version_string()) == "15.2.0");
} @test

// The buffer guesses the direction of right to left text from its script.
guesses_the_direction_of_hebrew :: () {
    buffer := hb_buffer_create();

    defer hb_buffer_destroy(buffer);

    text := "\xd7\x90\xd7\x91";

    hb_buffer_add_utf8(buffer, text.data, cast(s32) text.count, 0, -1);
    hb_buffer_guess_segment_properties(buffer);
    expect(hb_buffer_get_direction(buffer) == .RTL);
    expect(hb_buffer_get_script(buffer) == .HB_SCRIPT_HEBREW);
} @test
