// The checksums and fast hashes against published values (the `digest-conformance` folder of the output directory, made by
// tools/conformance/digest/fetch.py):
//
// - the check value of every CRC the module implements, CRC-32/ISO-HDLC and CRC-32/ISCSI, as the reveng CRC
//   catalogue lists it, and their CRC and Adler-32 of many inputs from a generic implementation of the catalogue's
//   parameters (and `zlib`);
// - XXH32, XXH64 and XXH3 (seed 0) over the buffer of xxHash's sanity test, at every length and seed of the
//   project's `sanity_test_vectors.h`. A hash must also give the same value fed in two pieces.
#import "Basic";
#import "File";
#import "String";
#import "Extensions/System";
#import "Extensions/Digest";

failures := 0;
catalogue_checks := 0;
vectors := 0;
sanity_cases := 0;

fail :: (text: string) {
    failures += 1;

    if failures <= 20 print("FAIL: %\n", text);
}

hex_digit :: (c: u8) -> u8 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";

    return c - #char "a" + 10;
}

hex_number :: (text: string) -> u64 {
    value: u64;

    for text value = value * 16 + hex_digit(it);

    return value;
}

hex_bytes :: (text: string) -> [] u8 {
    if text == "-" return .[];

    result := NewArray(text.count / 2, u8);

    for 0..result.count - 1 result[it] = hex_digit(text[it * 2]) * 16 + hex_digit(text[it * 2 + 1]);

    return result;
}

read_lines :: (name: string) -> [] string, string {
    text, found := read_entire_file(tprint("%/digest-conformance/%", output_directory(), name));

    assert(found, "no vectors: build them with `PYTHONPATH=tools python3 tools/portable/build_portable.py data`");

    return split(text, "\n"), text;
}

// The check value of the catalogue entry `name` over "123456789".
catalogue_check :: () {
    lines, text := read_lines("crc-catalogue.txt");

    defer free(text);
    defer array_free(lines);

    for lines {
        fields := split(it, " ");

        defer array_free(fields);

        if fields.count != 8 continue;

        // `name width poly init refin refout xorout check`
        want := hex_number(fields[7]);

        if fields[0] == "CRC-32/ISO-HDLC" {
            catalogue_checks += 1;

            if checksum(.CRC32, "123456789") != want fail(tprint("CRC-32/ISO-HDLC check: got %, want %", formatInt(checksum(.CRC32, "123456789"), base = 16), fields[7]));
        } else if fields[0] == "CRC-32/ISCSI" {
            catalogue_checks += 1;

            if checksum(.CRC32C, "123456789") != want fail(tprint("CRC-32/ISCSI check: got %, want %", formatInt(checksum(.CRC32C, "123456789"), base = 16), fields[7]));
        }
    }
}

check_vectors :: () {
    lines, text := read_lines("crc-vectors.txt");

    defer free(text);
    defer array_free(lines);

    for lines {
        fields := split(it, " ");

        defer array_free(fields);

        if fields.count != 3 continue;

        data := hex_bytes(fields[1]);

        defer array_free(data);
        want := hex_number(fields[2]);
        got: u64;

        if fields[0] == "CRC-32/ISO-HDLC" got = checksum(.CRC32, data);
        else if fields[0] == "CRC-32/ISCSI" got = checksum(.CRC32C, data);
        else if fields[0] == "ADLER-32" got = checksum(.ADLER32, data);
        else {
            fail(tprint("unknown checksum %", fields[0]));
            continue;
        }

        vectors += 1;

        if got != want fail(tprint("% of % bytes: got %, want %", fields[0], data.count, formatInt(got, base = 16), fields[2]));
    }
}

// The buffer of xxHash's sanity test: the high byte of each step of a multiplicative generator.
sanity_buffer :: (count: s64) -> [] u8 {
    data := NewArray(count, u8);
    state: u64 = 2654435761;

    for 0..count - 1 {
        data[it] = cast(u8) (state >> 56);
        state *= 11400714785074694797;
    }

    return data;
}

check_xxhash :: () {
    lines, text := read_lines("xxhash.txt");

    defer free(text);
    defer array_free(lines);
    data := sanity_buffer(4200);

    defer array_free(data);

    for lines {
        fields := split(it, " ");

        defer array_free(fields);

        if fields.count != 4 continue;

        length, _ := string_to_int(fields[1]);
        seed := hex_number(fields[2]);
        want := hex_number(fields[3]);
        input: [] u8 = .{ length, data.data };
        half := length / 2;
        got, in_pieces: u64;

        if fields[0] == "xxh32" {
            got = checksum(.XXH32, input, seed);
            h := begin(.XXH32, seed);

            update(*h, string.{ half, data.data });
            update(*h, string.{ length - half, data.data + half });

            for finish(*h).bytes in_pieces = (in_pieces << 8) | it;
        } else if fields[0] == "xxh64" {
            got = checksum(.XXH64, input, seed);
            h := begin(.XXH64, seed);

            update(*h, string.{ half, data.data });
            update(*h, string.{ length - half, data.data + half });

            for finish(*h).bytes in_pieces = (in_pieces << 8) | it;
        } else {
            got = xxh3(input);
            in_pieces = got;
        }

        sanity_cases += 1;

        if got != want || in_pieces != want fail(tprint("% of % bytes, seed %: got %, in pieces %, want %", fields[0], length, fields[2], formatInt(got, base = 16), formatInt(in_pieces, base = 16), fields[3]));
    }
}

main :: () {
    catalogue_check();
    check_vectors();
    check_xxhash();

    if catalogue_checks != 2 || vectors < 250 || sanity_cases != 20805 failures += 1;

    if failures {
        print("% failures (% catalogue checks, % vectors, % sanity cases)\n", failures, catalogue_checks, vectors, sanity_cases);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
