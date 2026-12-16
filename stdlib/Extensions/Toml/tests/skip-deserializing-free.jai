#import "Basic";
#import "Extensions/Toml";

// `free_toml` releases what decoding allocated. A field that is never decoded belongs to the
// caller, so a literal in it is left alone, as `free_json` leaves it. The list of ignored keys
// is not decoded either, yet the decoder fills it and `free_toml` still releases it.
Doc :: struct {
    name: string;
    cache: string; @toml(skip_deserializing)
    kept: [..] int; @toml(skip)
    extra: [..] Toml_Unknown; @toml(unknown)
}

main :: () {
    doc, error := from_toml(Doc, "name = 'n'\nsurprise = 1\n");

    assert(error.kind == .NONE, error.message);
    assert(doc.extra.count == 1);

    doc.cache = "literal";
    array_add(*doc.kept, 7);

    free_toml(*doc);

    assert(doc.name.count == 0);
    assert(doc.extra.count == 0 && !doc.extra.data);
    assert(doc.cache == "literal", doc.cache);
    assert(doc.kept.count == 1 && doc.kept[0] == 7);

    array_reset(*doc.kept);
}

//= exit 0
