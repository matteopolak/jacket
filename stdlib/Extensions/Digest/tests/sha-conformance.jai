// SHA-1, SHA-224, SHA-256, SHA-384, SHA-512 and SHA-512/256 against NIST's CAVP byte-oriented vectors
// (the `digest-conformance` folder of the output directory, made by tools/digest_conformance/fetch.py): the short and long message files, each
// message fed whole and in two pieces, and the Monte Carlo test of every algorithm.
#import "Basic";
#import "File";
#import "String";
#import "Extensions/System";
#import "Extensions/Digest";

failures := 0;
messages := 0;
monte_rounds := 0;

fail :: (text: string) {
    failures += 1;

    if failures <= 20 print("FAIL: %\n", text);
}

hex_digit :: (c: u8) -> u8 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;

    return c - #char "A" + 10;
}

from_hex_text :: (text: string, count: s64) -> [] u8 {
    result := NewArray(count, u8);

    for 0..count - 1 result[it] = hex_digit(text[it * 2]) * 16 + hex_digit(text[it * 2 + 1]);

    return result;
}

// The value after `name = ` on `line`, or "" when it is another line.
value_of :: (line: string, name: string) -> string {
    if !begins_with(line, name) return "";

    return trim(string.{ line.count - name.count, line.data + name.count }, " =\r");
}

check_messages :: ($A: Algorithm, stem: string, file: string) {
    text, found := read_entire_file(tprint("%/digest-conformance/sha/%", output_directory(), file));

    assert(found, "no vectors: build them with `PYTHONPATH=tools python3 tools/portable/build_portable.py data`");
    defer free(text);
    lines := split(text, "\n");

    defer array_free(lines);
    bits := -1;
    message: [] u8;

    defer array_free(message);

    for lines {
        line := trim(it, "\r");

        if begins_with(line, "Len =") {
            bits, _ = string_to_int(value_of(line, "Len"));
        } else if begins_with(line, "Msg =") {
            array_free(message);
            message = from_hex_text(value_of(line, "Msg"), bits / 8);
        } else if begins_with(line, "MD =") {
            expected := value_of(line, "MD");

            reset_temporary_storage();

            actual := to_hex(digest(A, message));

            if actual != expected fail(tprint("% of % bits: got %, want %", stem, bits, actual, expected));

            half := message.count / 2;
            h := begin(A);

            update(*h, string.{ half, message.data });
            update(*h, string.{ message.count - half, message.data + half });
            pieces := to_hex(finish(*h));

            if pieces != expected fail(tprint("% of % bits in two pieces: got %, want %", stem, bits, pieces, expected));

            messages += 1;
        }
    }
}

// The Monte Carlo test: 100 outputs, each from 1000 chained digests of the three before.
check_monte :: ($A: Algorithm, stem: string) {
    text, found := read_entire_file(tprint("%/digest-conformance/sha/%Monte.rsp", output_directory(), stem));

    assert(found, "no vectors: build them with `PYTHONPATH=tools python3 tools/portable/build_portable.py data`");
    defer free(text);
    lines := split(text, "\n");

    defer array_free(lines);
    size :: #run digest_size(A);
    seed: [] u8;

    defer array_free(seed);

    for lines {
        line := trim(it, "\r");

        if begins_with(line, "Seed =") {
            array_free(seed);
            seed = from_hex_text(value_of(line, "Seed"), size);
        } else if begins_with(line, "MD =") {
            expected := value_of(line, "MD");
            window: [3][size] u8;

            for 0..2 for byte: 0..size - 1 window[it][byte] = seed[byte];

            for 3..1002 {
                joined: [size * 3] u8;

                for part: 0..2 for byte : 0..size - 1 joined[part * size + byte] = window[(it - 3 + part) % 3][byte];

                view: [] u8 = joined;
                next := digest(A, view);

                window[it % 3] = next.bytes;
            }

            last := window[1002 % 3];

            reset_temporary_storage();

            actual := to_hex(Sum(size).{ last });

            if actual != expected fail(tprint("% Monte Carlo output %: got %, want %", stem, monte_rounds % 100, actual, expected));

            array_free(seed);
            seed = from_hex_text(actual, size);
            monte_rounds += 1;
        }
    }
}

main :: () {
    check_messages(.SHA1, "SHA-1", "SHA1ShortMsg.rsp");
    check_messages(.SHA1, "SHA-1", "SHA1LongMsg.rsp");
    check_messages(.SHA224, "SHA-224", "SHA224ShortMsg.rsp");
    check_messages(.SHA224, "SHA-224", "SHA224LongMsg.rsp");
    check_messages(.SHA256, "SHA-256", "SHA256ShortMsg.rsp");
    check_messages(.SHA256, "SHA-256", "SHA256LongMsg.rsp");
    check_messages(.SHA384, "SHA-384", "SHA384ShortMsg.rsp");
    check_messages(.SHA384, "SHA-384", "SHA384LongMsg.rsp");
    check_messages(.SHA512, "SHA-512", "SHA512ShortMsg.rsp");
    check_messages(.SHA512, "SHA-512", "SHA512LongMsg.rsp");
    check_messages(.SHA512_256, "SHA-512/256", "SHA512_256ShortMsg.rsp");
    check_messages(.SHA512_256, "SHA-512/256", "SHA512_256LongMsg.rsp");

    check_monte(.SHA1, "SHA1");
    check_monte(.SHA224, "SHA224");
    check_monte(.SHA256, "SHA256");
    check_monte(.SHA384, "SHA384");
    check_monte(.SHA512, "SHA512");
    check_monte(.SHA512_256, "SHA512_256");

    if messages != 1158 || monte_rounds != 600 failures += 1;

    if failures {
        print("% failures, % messages, % Monte Carlo outputs\n", failures, messages, monte_rounds);
        exit(1);
    }

    print("ok\n");
}

//= stdout
//| ok
