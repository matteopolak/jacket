DELIMITERS :: string.[",", ";", "\t", "|", ":"];

// Options drawn from the choices a caller has: delimiter, quote, trimming, strictness and a header row.
csv_random_options :: (r: *Rng) -> Target.Csv_Options {
    options: Target.Csv_Options;
    options.delimiter = DELIMITERS[below(r, DELIMITERS.count)][0];
    options.quote = ifx chance(r, 4) then cast(u8) #char "'" else cast(u8) #char "\"";
    options.header = chance(r, 3);
    options.trim = chance(r, 3);
    options.lax_quotes = chance(r, 3);
    options.require_equal_width = chance(r, 4);
    options.max_field_bytes = ifx chance(r, 4) then 8 else 1 << 20;
    options.max_fields = ifx chance(r, 4) then 3 else 16384;
    options.max_record_bytes = ifx chance(r, 4) then 32 else 16 << 20;
    options.line_ending = cast(Target.Csv_Line_Ending) below(r, 3);

    return options;
}

// Text shaped like CSV: fields with quotes, separators and line ends, so the reader's states are reached.
csv_random_text :: (r: *Rng, options: Target.Csv_Options) -> string {
    pieces := string.["a", "bc", "", " ", "\"", "\"\"", "\r\n", "\n", "\r", "é", "0", "-1.5"];
    builder: String_Builder;

    for 0..below(r, 40) {
        choice := below(r, 14);

        if choice < pieces.count append(*builder, pieces[choice]);
        else if choice == 12 append(*builder, string.{ 1, *options.delimiter });
        else append(*builder, string.{ 1, *options.quote });
    }

    return builder_to_string(*builder,, temp);
}

// The records and the error a document reads as, for comparing two readers.
csv_summary :: (input: string, options: Target.Csv_Options, bytewise: bool) -> string {
    reader := Target.csv_reader(.{ input.count, input.data }, options);

    defer Target.csv_reader_free(*reader);
    reader.core.bytewise = bytewise;

    builder: String_Builder;

    for 1..1000 {
        fields, present, error := Target.csv_next(*reader);

        if error.kind != .NONE {
            print_to_builder(*builder, "error % % %:%", error.kind, error.offset, error.line, error.column);
            break;
        }

        if !present break;

        for fields print_to_builder(*builder, "[%]", it);

        append(*builder, "\n");
    }

    return builder_to_string(*builder,, temp);
}

// The block scanner and the byte-by-byte reader agree on every document, valid or not.
fuzz_csv_scanners_agree :: (r: *Rng) {
    options := csv_random_options(r);
    input := ifx chance(r, 3) then gen(r, string) else csv_random_text(r, options);

    assert(csv_summary(input, options, false) == csv_summary(input, options, true), "block scanner and byte reader agree");
}

// Records written read back as the same fields, whatever they hold, for every delimiter and line ending.
fuzz_csv_round_trip :: (r: *Rng) {
    options := csv_random_options(r);
    options.header = false;
    options.trim = false;
    options.require_equal_width = false;
    options.max_field_bytes = 1 << 20;
    options.max_fields = 16384;
    options.max_record_bytes = 16 << 20;

    rows: [..][..] string;
    rows.allocator = temp;
    builder: String_Builder;

    for 0..below(r, 4) {
        fields: [..] string;
        fields.allocator = temp;

        for 0..below(r, 4) {
            text := gen(r, string);
            if chance(r, 3) text = csv_random_text(r, options);
            array_add(*fields, text);
        }

        error := Target.csv_write_record(*builder, fields, options);

        assert(error.kind == .NONE, "a record with fields writes");
        array_add(*rows, fields);
    }

    text := builder_to_string(*builder,, temp);
    reader := Target.csv_reader(.{ text.count, text.data }, options);

    defer Target.csv_reader_free(*reader);

    for row: rows {
        fields, present, error := Target.csv_next(*reader);

        assert(error.kind == .NONE && present, "a written record reads back");
        assert(fields.count == row.count, "field count survives");

        for row assert(fields[it_index] == it, "field survives");
    }

    _, present, error := Target.csv_next(*reader);

    assert(!present && error.kind == .NONE, "nothing follows the last record");
}
