#import "Basic";
#import "String";
#import "Extensions/Csv";
#import "Extensions/Testing";

records :: () {
    reader := csv_reader(cast([] u8) "\xef\xbb\xbfa,b\r\n\"x,y\",\"a\"\"b\"\r\n\"one\rtwo\nthree\",z\r");

    defer free(*reader);
    expected := string.["a", "b", "x,y", "a\"b", "one\rtwo\nthree", "z"];

    for 0..2 {
        row, ok, error := next(*reader);

        require(ok && error.kind == .NONE);
        expect_equal(row.count, 2);
        expect_equal(row[0], expected[it * 2]);
        expect_equal(row[1], expected[it * 2 + 1]);
    }

    _, ok, error := next(*reader);

    expect(!ok && error.kind == .NONE);
} @test

roundtrip :: () {
    fields := string.["", "plain", " leading", "trailing ", "a,b", "a\"b", "\r\n", "é"];

    for trim: bool.[false, true] {
        builder: String_Builder;

        defer free_buffers(*builder);
        error := write_csv(*builder, fields, .{ trim = trim });

        require(error.kind == .NONE);
        text := builder_to_string(*builder);

        defer free(text);
        reader := csv_reader(cast([] u8) text, .{ trim = trim });

        defer free(*reader);
        row, ok, e := next(*reader);

        require(ok && e.kind == .NONE);
        expect_equal(row.count, fields.count);
        for row expect_equal(it, fields[it_index]);

        owned := copy(row);

        defer free_csv(*owned);
        next(*reader);
        for owned.fields expect_equal(it, fields[it_index]);
    }
} @test

// A reader skips a byte order mark at the start of a document, so a record that starts with one as
// data is quoted.
leading_byte_order_mark :: () {
    builder: String_Builder;
    fields := string.["\xef\xbb\xbfa", "\xef\xbb\xbfb"];

    expect_equal(write_csv(*builder, fields, .{ line_ending = .LF }).kind, Csv_Error_Kind.NONE);

    text := builder_to_string(*builder);

    defer free(text);

    expect_equal(text, "\"\xef\xbb\xbfa\",\xef\xbb\xbfb\n");

    reader := csv_reader(cast([] u8) text);

    defer free(*reader);

    row, ok := next(*reader);

    expect(ok && row.count == 2);
    expect_equal(row[0], fields[0]);
    expect_equal(row[1], fields[1]);
} @test

quote_runs :: () {
    builder: String_Builder;

    defer free_buffers(*builder);
    error := write_csv(*builder, string.["\"", "a\"\"b", "\"x", "x\"", "p,q\"r\"s", "plain"], .{ line_ending = .LF });

    require(error.kind == .NONE);
    text := builder_to_string(*builder);

    defer free(text);
    expect_equal(text, "\"\"\"\",\"a\"\"\"\"b\",\"\"\"x\",\"x\"\"\",\"p,q\"\"r\"\"s\",plain\n");
} @test

reject :: (text: string, kind: Csv_Error_Kind, options := Csv_Options.{}) {
    reader := csv_reader(cast([] u8) text, options);

    defer free(*reader);

    while true {
        _, ok, error := next(*reader);
        if !ok {
            expect_equal(error.kind, kind);
            break;
        }
    }
}

errors :: () {
    reject("a\"b", .QUOTE);
    reject("\"a", .QUOTE);
    reject("\"a\"x", .QUOTE);
    reject("abc", .FIELD_LIMIT, .{ max_field_bytes = 2 });
    reject("a,b", .FIELD_COUNT, .{ max_fields = 1 });
    reject("a,b", .RECORD_LIMIT, .{ max_record_bytes = 2 });
    reject("a,b\nx", .WIDTH, .{ require_equal_width = true });
    reject("", .OPTIONS, .{ delimiter = #char "\"" });
    reject("", .OPTIONS, .{ max_fields = 0 });
    reader := csv_reader(cast([] u8) "a\r\nb\"c");

    defer free(*reader);
    next(*reader);
    _, ok, error := next(*reader);

    expect(!ok && error.kind == .QUOTE);
    expect_equal(error.offset, 4);
    expect_equal(error.line, 2);
    expect_equal(error.column, 2);
} @test

dialects :: () {
    reader := csv_reader(cast([] u8) " a ;'b;b'; c'd\n", .{ delimiter = #char ";", quote = #char "'", trim = true, lax_quotes = true });

    defer free(*reader);
    row, ok, error := next(*reader);

    require(ok && error.kind == .NONE);
    expect_equal(row[0], "a");
    expect_equal(row[1], "b;b");
    expect_equal(row[2], "c'd");
    empty := csv_reader(cast([] u8) "\n\n");

    defer free(*empty);

    for 0..1 {
        r, valid := next(*empty);
        require(valid);
        expect_equal(r.count, 1);
        expect_equal(r[0], "");
    }

    _, valid := next(*empty);

    expect(!valid);
} @test

bounded_quote_suffix :: () {
    reject("\"x\"  ", .RECORD_LIMIT, .{ trim = true, max_record_bytes = 3 });
} @test @timeout(2)

writer_limits :: () {
    cases := Csv_Options.[.{ max_field_bytes = 1 }, .{ max_fields = 1 }, .{ max_record_bytes = 2 }, .{ quote = 10 }];
    kinds := Csv_Error_Kind.[.FIELD_LIMIT, .FIELD_COUNT, .RECORD_LIMIT, .OPTIONS];

    for options: cases {
        builder: String_Builder;

        defer free_buffers(*builder);
        append(*builder, "prefix");
        error := write_csv(*builder, string.["ab", "cd"], options);

        expect_equal(error.kind, kinds[it_index]);
        text := builder_to_string(*builder);

        defer free(text);
        expect_equal(text, "prefix");
    }

    for ending: Csv_Line_Ending.[.LF, .CR, .CRLF] {
        builder: String_Builder;

        defer free_buffers(*builder);
        e := write_csv(*builder, string.[""], .{ line_ending = ending });

        require(e.kind == .NONE);
        text := builder_to_string(*builder);

        defer free(text);
        expect_equal(text, ifx ending == .LF then "\n" else ifx ending == .CR then "\r" else "\r\n");
    }
} @test

lax_and_bounds :: () {
    reader := csv_reader(cast([] u8) "a\"b,x\r\n", .{ lax_quotes = true, max_field_bytes = 3, max_fields = 2, max_record_bytes = 8 });

    defer free(*reader);
    row, ok, error := next(*reader);

    require(ok && error.kind == .NONE);
    expect_equal(row[0], "a\"b");
    reject("a\"b,x\r\n", .RECORD_LIMIT, .{ lax_quotes = true, max_record_bytes = 6 });
    reject("\"abc\"", .FIELD_LIMIT, .{ max_field_bytes = 2 });
} @test

space_delimiter :: () {
    reader := csv_reader(cast([] u8) "\"a\" \"b\"\n", .{ delimiter = 32, trim = true });

    defer free(*reader);
    row, ok, error := next(*reader);

    require(ok && error.kind == .NONE);
    expect_equal(row.count, 2);
    expect_equal(row[1], "b");
} @test

malformed_ownership :: () {
    text := "a,b\r\n\"one\"\"two\nthree\",end\n";
    for length: 0..text.count {
        tally: Tally;

        {
            push_allocator(tally_proc, *tally);
            reader := csv_reader(cast([] u8) slice(text, 0, length));

            defer free(*reader);

            while true {
                fields, ok := next(*reader);
                if !ok break;
                owned := copy(fields);
                free_csv(*owned);
            }
        }

        expect_equal(tally.outstanding, 0);
    }
} @test

duplicate_headers :: () {
    reject("a,a\n1,2", .HEADER, .{ header = true });
} @test
