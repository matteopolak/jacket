// Every kind of field a row can hold is decoded and freed, and decoded again with a cell that is
// wrong in the field or after it, or with the text cut off at every byte; a tracking allocator
// counts the blocks left. One table of kinds makes the row structs. Rows are read whole by
// from_csv and one at a time by a reader that owns its strings and by one that borrows them.
//
//     jaic stdlib/Extensions/Csv/tests/field-shapes.jai -interp

#import "Basic";
#import "String";
#import "Extensions/Csv";
CT :: #import "Extensions/Testing";

failures := 0;

check :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;
    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

// A field type, a valid cell for it and a cell that does not decode (empty when any cell does).
Kind :: struct {
    name: string;
    type: string;
    good: string;
    bad: string;
}

KINDS :: Kind.[
    .{ "string", "string", "text", "" },
    .{ "pointer_to_string", "*string", "text", "" },
    .{ "int", "int", "7", "x" },
    .{ "pointer_to_int", "*int", "7", "x" },
    .{ "bool", "bool", "true", "maybe" },
    .{ "pointer_to_bool", "*bool", "true", "maybe" },
    .{ "float", "float64", "1.5", "x" },
    .{ "pointer_to_float", "*float64", "1.5", "x" },
];

// A Jai string literal for `text`.
quote :: (text: string) -> string {
    out: String_Builder;

    append(*out, "\"");

    for byte: cast([] u8) text {
        if byte == #char "\"" || byte == #char "\\" append(*out, "\\");

        append(*out, string.{ 1, *byte });
    }

    append(*out, "\"");

    return builder_to_string(*out,, temp);
}

// The row structs and the call that runs each of them.
generate_shapes :: () -> string {
    out: String_Builder;
    calls: String_Builder;

    for kind, id: KINDS {
        name := tprint("Shape_%", id);

        print(*out, "% :: struct {\nbefore: string;\nfield: %;\nafter: *string;\nlast: int;\n}\n", name, kind.type);
        print(*calls, "run_shape(%, %, %, %);\n", name, quote(kind.name), quote(kind.good), quote(kind.bad));
    }

    print(*out, "run_shapes :: () {\n%}\n", builder_to_string(*calls,, temp));

    return builder_to_string(*out,, temp);
}

#insert #run generate_shapes();

HEADER :: "before,field,after,last\n";

Way :: enum {
    WHOLE;
    OWNED_READER;
    BORROWED_READER;
}

// Decodes under the tracking allocator and frees what came back.
decode_and_release :: ($T: Type, way: Way, text: string, label: string, expectation: bool) {
    tally: CT.Tally;
    succeeded := true;

    {
        push_allocator(CT.tally_proc, *tally);

        if way == .WHOLE {
            rows, error := from_csv(T, text, .{ header = true });

            succeeded = error.kind == .NONE;
            free_csv(*rows);
        } else {
            reader := csv_reader(T, cast([] u8) text, .{ header = true, borrow = way == .BORROWED_READER });

            for 0..text.count {
                row, present, error := next(*reader);

                if error.kind != .NONE succeeded = false;

                if !present || error.kind != .NONE break;

                free_csv(*reader, *row);
            }

            free(*reader);
        }
    }

    // A cut-off text may still be whole rows, so only a text that must decode is checked for it.
    if expectation check(succeeded, tprint("% did not decode", label));

    check(tally.outstanding == 0, tprint("% left % blocks allocated", label, tally.outstanding));
}

run_way :: ($T: Type, way: Way, label: string, good_field: string, bad_field: string) {
    good := tprint("%b,%,a,3\nb2,%,a2,4\n", HEADER, good_field, good_field);

    decode_and_release(T, way, good, tprint("% (valid)", label), true);

    // The cell that does not decode comes after the strings and pointers read before it.
    if bad_field.count decode_and_release(T, way, tprint("%b,%,a,3\n", HEADER, bad_field), tprint("% (wrong cell)", label), false);

    decode_and_release(T, way, tprint("%b,%,a,x\n", HEADER, good_field), tprint("% (wrong last cell)", label), false);

    for length: 0..good.count - 1 {
        if !CT.sampled_cut(length, good.count) continue;

        decode_and_release(T, way, slice(good, 0, length), tprint("% (first % bytes)", label, length), false);
    }
}

run_shape :: ($T: Type, label: string, good_field: string, bad_field: string) {
    for way: Way.[.WHOLE, .OWNED_READER, .BORROWED_READER] {
        run_way(T, way, tprint("% %", label, way), good_field, bad_field);
    }
}

main :: () {
    run_shapes();

    assert(failures == 0);
    print("ok\n");
}

//= exit 0
