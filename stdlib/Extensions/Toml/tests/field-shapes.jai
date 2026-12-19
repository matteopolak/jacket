// Every kind of field next to every kind of element is decoded and freed, and decoded again with a
// document that is wrong inside it or cut off at every byte; a tracking allocator counts the blocks left. One table of
// containers and one of elements make the structs, so a kind added to either is covered with all
// the others. Toml_Value appears directly, behind a pointer and inside a view.
//
//     jaic stdlib/Extensions/Toml/tests/field-shapes.jai -interp

#import "Basic";
#import "String";
#import "Hash_Table";
#import "Extensions/Toml";

failures := 0;

check :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;
    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

CT :: #import "Extensions/Testing";

Leaf :: struct {
    label: string;
    values: [..] int;
}

// A container is a type template (`%` is the element) and the TOML of a field of it, with `%` for
// each element.
Container :: struct {
    name: string;
    type: string;
    toml: string;
}

// An element is a type, a valid TOML value of it and one that is wrong deep inside.
Element :: struct {
    name: string;
    type: string;
    good: string;
    bad: string;
}

CONTAINERS :: Container.[
    .{ "plain", "%", "%" },
    .{ "pointer", "*%", "%" },
    .{ "view", "[] %", "[%, %]" },
    .{ "array", "[..] %", "[%, %]" },
    .{ "fixed", "[2] %", "[%, %]" },
    .{ "table", "Table(string, %)", "{ a = %, b = % }" },
];

ELEMENTS :: Element.[
    .{ "string", "string", "'text'", "5" },
    .{ "leaf", "Leaf", "{ label = 'x', values = [1, 2] }", "{ label = 'x', values = ['no'] }" },
    .{ "value", "Toml_Value", "{ k = [1, 'two', { z = 1 }], s = 't' }", "[1, " },
    .{ "pointer_to_value", "*Toml_Value", "{ k = [1, 'two'] }", "[1, " },
    .{ "pointer_to_leaf", "*Leaf", "{ label = 'x', values = [3] }", "{ label = 1 }" },
    .{ "view_of_value", "[] Toml_Value", "[{ k = 1 }, 's', [1]]", "[{ k = 1 }, " },
    .{ "view_of_leaves", "[] Leaf", "[{ label = 'x', values = [1] }]", "[{ label = 'x', values = [1] }, 7]" },
    .{ "array_of_strings", "[..] string", "['a', 'b']", "['a', 2]" },
    .{ "table_of_values", "Table(string, Toml_Value)", "{ a = [1], b = { c = 'd' } }", "{ a = [1], b = }" },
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

// The text of `template` with each `%` replaced by `piece`.
fill :: (template: string, piece: string) -> string {
    out: String_Builder;

    for byte: cast([] u8) template {
        if byte == #char "%" append(*out, piece);
        else append(*out, string.{ 1, *byte });
    }

    return builder_to_string(*out,, temp);
}

// The shape structs and the call that runs each of them.
generate_shapes :: () -> string {
    out: String_Builder;
    calls: String_Builder;

    id := 0;

    for container: CONTAINERS {
        for element: ELEMENTS {
            name := tprint("Shape_%", id);

            print(*out, "% :: struct {\nbefore: string;\nfield: %;\nafter: [..] string;\n}\n", name, fill(container.type, element.type));

            good := fill(container.toml, element.good);
            bad := fill(container.toml, element.bad);

            print(*calls, "run_shape(%, %, %, %);\n", name, quote(tprint("% of %", container.name, element.name)), quote(good), quote(bad));

            id += 1;
        }
    }

    print(*out, "run_shapes :: () {\n%}\n", builder_to_string(*calls,, temp));

    return builder_to_string(*out,, temp);
}

#insert #run generate_shapes();

document :: (field: string) -> string {
    return tprint("before = 'b'\nfield = %\nafter = ['x', 'y']\n", field);
}

// Decodes under the tracking allocator; whatever came back is freed, and nothing may be left.
decode_and_release :: ($T: Type, text: string, label: string, expectation: bool) {
    tally: CT.Tally;
    succeeded: bool;

    {
        push_allocator(CT.tally_proc, *tally);

        value, error := from_toml(T, text);

        succeeded = error.kind == .NONE;

        if succeeded free_toml(*value);
    }

    check(succeeded == expectation, tprint("% %", label, ifx expectation then "did not decode" else "decoded"));

    check(tally.outstanding == 0, tprint("% left % blocks allocated", label, tally.outstanding));
}

run_shape :: ($T: Type, label: string, good_field: string, bad_field: string) {
    good := document(good_field);

    decode_and_release(T, good, tprint("% (valid)", label), true);

    // Wrong deep inside the field: nothing the decoder allocated for it, or before it, survives.
    decode_and_release(T, document(bad_field), tprint("% (wrong value)", label), false);

    // Cut off at every offset but the last, which only drops the final newline.
    for length: 0..good.count - 2 {
        if !CT.sampled_cut(length, good.count) continue;

        decode_and_release(T, slice(good, 0, length), tprint("% (first % bytes)", label, length), false);
    }
}

main :: () {
    run_shapes();

    assert(failures == 0);
    print("ok\n");
}

//= exit 0
