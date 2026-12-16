// WAV LIST/INFO tags: the text chunks of a RIFF INFO list, wherever the list sits in the file.
// The tests of this folder share one scope, so `Audio` and the imports come from reader.jai.

put_u32 :: (out: *[..] u8, value: s64) {
    for 0..3 array_add(out, cast,trunc(u8) (value >> (8 * it)));
}

put_text :: (out: *[..] u8, text: string) {
    for text array_add(out, it);
}

// A RIFF chunk: id, little-endian size, data, and a pad byte when the size is odd.
chunk :: (out: *[..] u8, id: string, data: string) {
    put_text(out, id);
    put_u32(out, data.count);
    put_text(out, data);
    if data.count % 2 != 0 array_add(out, 0);
}

// One INFO text item: the string is stored with a terminating NUL, which counts toward the size.
// (No `tprint` here: it would overwrite the harness's `temp_dir` string.)
info :: (out: *[..] u8, id: string, text: string) {
    put_text(out, id);
    put_u32(out, text.count + 1);
    put_text(out, text);
    array_add(out, 0);
    if text.count % 2 == 0 array_add(out, 0);
}

list :: (form: string, items: [] u8) -> string {
    body: [..] u8;

    put_text(*body, form);
    for items array_add(*body, it);

    holder: [..] u8;

    chunk(*holder, "LIST", .{ body.count, body.data });
    array_free(body);

    return .{ holder.count, holder.data };
}

// A mono 8 kHz 16-bit file with two frames of audio, `before` between `fmt ` and `data` and `after`
// behind the samples.
wav :: (before: string, after: string) -> [] u8 {
    out: [..] u8;

    put_text(*out, "RIFF");
    put_u32(*out, 0);
    put_text(*out, "WAVE");
    chunk(*out, "fmt ", "\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00");
    put_text(*out, before);
    chunk(*out, "data", "\x01\x00\x02\x00");
    put_text(*out, after);

    size := out.count - 8;
    for 0..3 out[4 + it] = cast,trunc(u8) (size >> (8 * it));

    return out;
}

open_wav :: (t: *Test, name: string, bytes: [] u8, r: *Audio.Reader) -> bool {
    path := tprint("%/%", temp_dir(t), name);

    if !write_entire_file(path, .{ bytes.count, bytes.data }) return false;

    return Audio.open(r, path);
}

info_before_and_after_the_samples :: (t: *Test) {
    items: [..] u8;

    defer array_free(items);
    info(*items, "INAM", "Song");
    info(*items, "IART", "An Artist");
    info(*items, "IPRD", "The Album");
    info(*items, "IGNR", "Folk");
    info(*items, "ICRD", "2024-05-06");
    info(*items, "ITRK", "7");
    info(*items, "ICMT", "hello");

    tags := list("INFO", items);

    defer free(tags);

    for place: 0..1 {
        bytes := ifx place == 0 then wav(tags, "") else wav("", tags);

        defer array_free(bytes);
        r: Audio.Reader;

        require(open_wav(t, ifx place == 0 then "before.wav" else "after.wav", bytes, *r));
        defer Audio.close(*r);
        expect_equal(r.frames, 2);
        expect_equal(r.title, "Song");
        expect_equal(r.artist, "An Artist");
        expect_equal(r.album, "The Album");
        expect_equal(r.genre, "Folk");
        expect_equal(r.date, "2024-05-06");
        expect_equal(r.track, "7");
        expect_equal(r.comment, "hello");

        // The samples still read after the tags were found.
        output: [2] s16;

        expect_equal(Audio.read(*r, output), 2);
        expect_equal(output[0], 1);
        expect_equal(output[1], 2);
    }
} @test

latin1_text_becomes_utf8 :: (t: *Test) {
    items: [..] u8;

    defer array_free(items);
    // "caf\xe9" is Latin-1, "na\xc3\xafve" is already UTF-8.
    info(*items, "INAM", "caf\xe9");
    info(*items, "IART", "na\xc3\xafve");

    tags := list("INFO", items);

    defer free(tags);
    bytes := wav(tags, "");

    defer array_free(bytes);
    r: Audio.Reader;

    require(open_wav(t, "latin1.wav", bytes, *r));
    defer Audio.close(*r);
    expect_equal(r.title, "caf\xc3\xa9");
    expect_equal(r.artist, "na\xc3\xafve");
} @test

lists_that_are_not_info_and_bad_items_are_ignored :: (t: *Test) {
    // A LIST of another kind carries no tags.
    other: [..] u8;

    defer array_free(other);
    info(*other, "INAM", "Hidden");

    adtl := list("adtl", other);

    defer free(adtl);
    bytes := wav(adtl, "");

    defer array_free(bytes);
    r: Audio.Reader;

    require(open_wav(t, "adtl.wav", bytes, *r));
    expect_equal(r.title, "");
    Audio.close(*r);

    // The first of two items with the same id wins; an empty item leaves the field empty.
    items: [..] u8;

    defer array_free(items);
    info(*items, "IART", "First");
    info(*items, "IART", "Second");
    info(*items, "INAM", "");

    tags := list("INFO", items);

    defer free(tags);
    again := wav(tags, "");

    defer array_free(again);
    require(open_wav(t, "dup.wav", again, *r));
    expect_equal(r.artist, "First");
    expect_equal(r.title, "");
    Audio.close(*r);

    // An item whose size runs past its list ends the list; earlier items and the audio survive.
    broken: [..] u8;

    defer array_free(broken);
    info(*broken, "INAM", "Kept");
    put_text(*broken, "IART");
    put_u32(*broken, 1000);
    put_text(*broken, "short");

    damaged := list("INFO", broken);

    defer free(damaged);
    cut := wav(damaged, "");

    defer array_free(cut);
    require(open_wav(t, "broken.wav", cut, *r));
    defer Audio.close(*r);
    expect_equal(r.title, "Kept");
    expect_equal(r.artist, "");
    expect_equal(r.frames, 2);
} @test

oversized_items_are_dropped_not_fatal :: (t: *Test) {
    items: [..] u8;

    defer array_free(items);
    info(*items, "INAM", "x");
    big := alloc_string(100000);

    defer free(big);
    memset(big.data, #char "y", big.count);
    info(*items, "IART", big);
    info(*items, "IPRD", "Small");

    tags := list("INFO", items);

    defer free(tags);
    bytes := wav(tags, "");

    defer array_free(bytes);
    r: Audio.Reader;

    require(open_wav(t, "big.wav", bytes, *r));
    defer Audio.close(*r);
    expect_equal(r.title, "x");
    expect_equal(r.artist, "");
    expect_equal(r.album, "Small");
    expect_equal(r.frames, 2);
} @test

untagged_files_have_empty_tags :: (t: *Test) {
    bytes := wav("", "");

    defer array_free(bytes);
    r: Audio.Reader;

    require(open_wav(t, "plain.wav", bytes, *r));
    defer Audio.close(*r);
    expect_equal(r.title, "");
    expect_equal(r.genre, "");
    expect_equal(r.comment, "");
} @test
