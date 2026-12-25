// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs OpenGL, which has no binding for Android, iOS or wasm")
// Ours: a font with a damaged or unfamiliar substitution table loads and draws without the features it spoils, instead
// of stopping the program when one is turned on
#import "Basic";
#import "File";
#import "String";
S :: #import "Simp";

word :: (data: [] u8, at: int) -> int {
    return (cast(int) data[at]) << 8 | data[at + 1];
}

put :: (data: [] u8, at: int, value: int) {
    data[at] = cast(u8) (value >> 8);
    data[at + 1] = cast(u8) (value & 255);
}

Places :: struct {
    version, feature_list, lookup_index, flags, extension_format, format, coverage_format, substitutes, alternate_format, lookup_type: int;
}

// Where the parts of the fixture's table are: `smcp` has two lookups (an extension, then a single substitution) and
// `lnum` an alternate substitution.
find_places :: (data: [] u8) -> Places {
    gsub := 0;

    for 0..word(data, 4) - 1 {
        record := 12 + 16 * it;
        if slice(cast(string) data, record, 4) == "GSUB" gsub = word(data, record + 8) << 16 | word(data, record + 10);
    }

    assert(gsub != 0);

    features := gsub + word(data, gsub + 6);
    lookups := gsub + word(data, gsub + 8);
    smallcaps, lining: int;

    for 0..word(data, features) - 1 {
        record := features + 2 + 6 * it;
        tag := slice(cast(string) data, record, 4);

        if tag == "smcp" smallcaps = features + word(data, record + 4);
        if tag == "lnum" lining = features + word(data, record + 4);
    }

    lookup_of :: (data: [] u8, lookups: int, feature: int, index: int) -> int {
        return lookups + word(data, lookups + 2 + 2 * word(data, feature + 4 + 2 * index));
    }

    first := lookup_of(data, lookups, smallcaps, 0);
    second := lookup_of(data, lookups, smallcaps, 1);
    alternate := lookup_of(data, lookups, lining, 0);
    single := second + word(data, second + 6);

    places: Places;

    places.version = gsub;
    places.feature_list = gsub + 6;
    places.lookup_index = smallcaps + 4;
    places.flags = first + 2;
    places.extension_format = first + word(data, first + 6);
    places.format = single;
    places.coverage_format = single + word(data, single + 2);
    places.alternate_format = alternate + word(data, alternate + 6);
    places.substitutes = places.alternate_format + 4;
    places.lookup_type = second;

    return places;
}

main :: () {
    bytes, ok := read_entire_file("fixtures/feature-font.ttf");

    assert(ok);

    places := find_places(cast([] u8) bytes);

    Case :: struct {
        name: string;
        at: int;
        value: int;
        a: u32; // the glyph of "a" in small capitals: 2 is the plain one, 8 the small capital
        one: u32; // the glyph of "1" as a lining figure: 4 plain, 5 lining
    }

    cases := Case.[
        .{ "a later version", places.version, 2, 2, 4 },
        .{ "a feature list outside the table", places.feature_list, 0xfff0, 2, 4 },
        .{ "a lookup that is not there", places.lookup_index, 0x7fff, 2, 5 },
        .{ "reserved lookup flags", places.flags, 0x00e0, 2, 5 },
        .{ "an unknown extension format", places.extension_format, 2, 2, 5 },
        .{ "an unknown substitution format", places.format, 9, 2, 5 },
        .{ "an unknown coverage format", places.coverage_format, 9, 2, 5 },
        .{ "fewer alternates than covered glyphs", places.substitutes, 0, 8, 4 },
        .{ "an unknown alternate format", places.alternate_format, 2, 8, 4 },
        .{ "a ligature lookup", places.lookup_type, 4, 0, 5 },
    ];

    for item: cases {
        copy := copy_string(cast(string) bytes);

        put(cast([] u8) copy, item.at, item.value);

        path := tprint("damaged-gsub-%.ttf", it_index);

        assert(write_entire_file(path, copy));
        defer file_delete(path);

        font := S.load_font("", path, 32);

        assert(font != null, item.name);
        S.prepare_text(font, "a1", .SMALLCAPS | .LINING_FIGURES);

        a := font.temporary_glyphs[0].glyph_index_within_font;
        one := font.temporary_glyphs[1].glyph_index_within_font;

        // Zero: whatever the lookups that are left make of the glyph.
        assert(!item.a || a == item.a, tprint("%: a is glyph %", item.name, a));
        assert(one == item.one, tprint("%: 1 is glyph %", item.name, one));
    }

    print("ok\n");
}

//= stdout
//| ok
//= exit 0
