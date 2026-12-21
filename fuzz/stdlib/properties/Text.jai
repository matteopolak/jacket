// `split` needs a non-empty separator and `free_parts` an array that `split` or `split_lines` made.

// The pieces and the separators between them are the text again, and the arrays free.
fuzz_text_split :: (r: *Rng) {
    text := gen(r, string);
    separator := gen(r, string);

    if separator.count == 0 return;

    limit := below(r, 8) - 1;
    parts := Target.split(text, separator, limit);

    defer Target.free_parts(parts);

    if limit > 0 assert(parts.count <= limit, "a limit bounds the pieces");

    at := 0;

    for parts {
        if it_index > 0 {
            assert(string.{ separator.count, text.data + at } == separator, "pieces are apart by the separator");
            at += separator.count;
        }

        assert(it.data == text.data + at, "a piece is a slice of the text");
        at += it.count;
    }

    assert(at == text.count, "the pieces cover the text");

    lines := Target.split_lines(text);

    Target.free_parts(lines);
}
