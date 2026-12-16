#import "Basic";
#import "Extensions/Toml";

// A quoted empty name is a key, as TOML allows (`"" = 1`), and Json allows too. Without the
// quotes `rename=` still has no name.
Doc :: struct {
    value: string; @toml(rename="")
    count: int;
}

main :: () {
    text, error := to_toml(Doc.{ "yes", 2 });

    assert(error.kind == .NONE, error.message);
    defer free(text);
    assert(text == "\"\" = \"yes\"\ncount = 2\n", text);

    doc, read_error := from_toml(Doc, text);

    assert(read_error.kind == .NONE, read_error.message);
    defer free_toml(*doc);
    assert(doc.value == "yes" && doc.count == 2);
}

//= exit 0
