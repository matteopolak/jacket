// A search steps through several bytes at a time where nothing happens. A match that starts and
// ends at every distance from the start of the text must still be found where it is, both ways.

#import "Basic";
Regex :: #import "Extensions/Regex";

main :: () {
    re, error := Regex.compile("[0-9]+[a-z]*;");

    assert(error.kind == .NONE);
    defer Regex.free(*re);

    for before: 0..20 for length : 1..20 {
        builder: String_Builder;
        for 1..before append(*builder, " ");
        for 1..length append(*builder, "7");

        append(*builder, "; and then nothing");
        text := builder_to_string(*builder,, temp);
        match, found := Regex.find(*re, text);

        assert(found && match.start == before && match.end == before + length + 1, "% before and % long: %..%", before, length, match.start, match.end);
        reset_temporary_storage();
    }
}

//= exit 0
