// The UUIDs of RFC 9562 (the `uuid-conformance` folder of the output directory, made by tools/conformance/uuid/fetch.py): every example of its
// appendices (versions 1 and 3 to 8), the example of its Figure 1 in all its notations, the nil and max UUIDs, the
// namespace IDs, and the version 3 and 5 UUIDs of the examples' names. Parsing and formatting, the version and
// variant bits, the name-based generators and the integer form must all agree with the RFC.
#import "Basic";
#import "File";
#import "String";
#import "Extensions/System";
U :: #import "Extensions/Uuid";

failures := 0;
checked := 0;
formats := 0;

fail :: (text: string) {
    failures += 1;

    if failures <= 20 print("FAIL: %\n", text);
}

hex_digit :: (c: u8) -> u8 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;

    return c - #char "A" + 10;
}

// The bytes of the 32 hex digits of `text`, ignoring its hyphens.
bytes_of_text :: (text: string) -> U.Uuid {
    id: U.Uuid;
    nibble := 0;

    for text {
        if it == #char "-" continue;

        id.bytes[nibble / 2] = (id.bytes[nibble / 2] << 4) | hex_digit(it);
        nibble += 1;
    }

    return id;
}

// The 128-bit unsigned integer written in decimal, as bytes in network order.
bytes_of_decimal :: (text: string) -> U.Uuid {
    id: U.Uuid;

    for text {
        carry: u32 = it - #char "0";

        for 0..15 {
            index := 15 - it;
            value := cast(u32) id.bytes[index] * 10 + carry;

            id.bytes[index] = cast(u8) (value & 255);
            carry = value >> 8;
        }
    }

    return id;
}

variant_name :: (variant: U.Uuid_Variant) -> string {
    if variant == {
        case .NCS; return "NCS";
        case .RFC; return "RFC";
        case .MICROSOFT; return "MICROSOFT";
        case .FUTURE; return "FUTURE";
    }

    return "";
}

parse_ok :: (text: string) -> U.Uuid {
    id, error := U.parse_uuid(text);

    if error.kind != .NONE fail(tprint("`%` did not parse: %", text, error.message));

    return id;
}

check_uuid :: (text: string, version: s64, variant: string) {
    id := parse_ok(text);
    expected := bytes_of_text(text);

    if id != expected fail(tprint("`%` parsed to other bytes", text));
    if U.uuid_version(id) != cast(u8) version fail(tprint("`%`: version %, want %", text, U.uuid_version(id), version));
    if variant_name(U.uuid_variant(id)) != variant fail(tprint("`%`: variant %, want %", text, variant_name(U.uuid_variant(id)), variant));

    formatted := U.format_uuid(id);

    defer free(formatted);

    wanted := to_lower_copy(text);

    defer free(wanted);

    if formatted != wanted fail(tprint("`%` formatted as `%`", text, formatted));

    // The other notations of the same UUID.
    lower := to_lower_copy(formatted);

    defer free(lower);

    upper := to_upper_copy(lower);

    defer free(upper);

    for notation: string.[tprint("urn:uuid:%", lower), tprint("{%}", lower), tprint("urn:uuid:%", upper), upper] {
        other, error := U.parse_uuid(notation);

        if error.kind != .NONE || other != id fail(tprint("notation `%` of `%`", notation, text));
    }

    checked += 1;
}

// The JSON Schema Test Suite's valid and invalid `uuid` strings: only the hex-and-dash form is a UUID there.
check_format_cases :: () {
    text, found := read_entire_file(tprint("%/uuid-conformance/format-cases.txt", output_directory()));

    assert(found, "no vectors: build them with `PYTHONPATH=tools python3 tools/portable/build_portable.py data`");
    defer free(text);
    lines := split(text, "\n");

    defer array_free(lines);

    for lines {
        fields := split(it, " ");

        defer array_free(fields);

        if fields.count != 3 continue;

        input := alloc_string(fields[1].count / 2);

        defer free(input);

        for 0..input.count - 1 input[it] = hex_digit(fields[1][it * 2]) * 16 + hex_digit(fields[1][it * 2 + 1]);

        _, error := U.parse_uuid(input);

        if (error.kind == .NONE) != (fields[0] == "1") fail(tprint("`%` (%): valid is %, parsed is %", input, fields[2], fields[0], error.kind == .NONE));

        formats += 1;
    }
}

main :: () {
    text, found := read_entire_file(tprint("%/uuid-conformance/vectors.txt", output_directory()));

    assert(found, "no vectors: build them with `PYTHONPATH=tools python3 tools/portable/build_portable.py data`");
    defer free(text);
    lines := split(text, "\n");

    defer array_free(lines);
    names := 0;
    namespaces := 0;
    versions: [16] bool;

    for lines {
        fields := split(it, " ");

        defer array_free(fields);

        if fields.count == 0 continue;

        if fields[0] == "uuid" && fields.count == 4 {
            version, _ := string_to_int(fields[2]);

            check_uuid(fields[1], version, fields[3]);
            versions[version] = true;
        } else if fields[0] == "name" && fields.count == 5 {
            version, _ := string_to_int(fields[1]);
            namespace := parse_ok(fields[2]);
            made: U.Uuid;

            if version == 3 made = U.uuid_v3(namespace, fields[3]);
            else made = U.uuid_v5(namespace, fields[3]);

            if made != parse_ok(fields[4]) fail(tprint("version % of `%` in %: got %", version, fields[3], fields[2], U.format_uuid(made)));

            names += 1;
        } else if fields[0] == "number" && fields.count == 3 {
            if bytes_of_decimal(fields[2]) != parse_ok(fields[1]) fail(tprint("the integer % is not %", fields[2], fields[1]));

            checked += 1;
        } else if fields[0] == "namespace" && fields.count == 3 {
            id := parse_ok(fields[2]);

            if U.uuid_version(id) != 1 || U.uuid_variant(id) != .RFC fail(tprint("namespace % is not a version 1 UUID", fields[1]));

            namespaces += 1;
        }
    }

    for version: 1..8 {
        if version == 2 continue;

        if !versions[version] fail(tprint("no example of version %", version));
    }

    check_format_cases();

    if formats != 21 fail(tprint("% suite strings checked", formats));

    if names != 2 || namespaces != 4 || checked < 12 fail(tprint("only % UUIDs, % names, % namespaces were checked", checked, names, namespaces));

    if failures {
        print("% failures\n", failures);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
