// Checksums and fast hashes against published check values, with the properties every streaming interface has to keep.
#import "Basic";
#import "Extensions/Digest";

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;

    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

pattern :: (count: int) -> [] u8 {
    bytes := NewArray(count, u8);

    for 0..count - 1 bytes[it] = cast,trunc(u8) (it * 7 + 3);

    return bytes;
}

main :: () {
    // The check value of every catalogue: the ASCII digits 1 to 9.
    expect(checksum(.CRC32, "123456789") == 0xCBF43926, "CRC-32 check value");
    expect(checksum(.CRC32C, "123456789") == 0xE3069283, "CRC-32C check value");
    expect(checksum(.ADLER32, "123456789") == 0x091E01DE, "Adler-32 check value");
    expect(checksum(.ADLER32, "Wikipedia") == 0x11E60398, "Adler-32 of Wikipedia");
    expect(checksum(.CRC32, "") == 0 && checksum(.ADLER32, "") == 1, "empty inputs");

    // CRC-64/WE: the catalogue's check value, and short strings against a bit-by-bit implementation.
    expect(checksum(.CRC64, "123456789") == 0x62EC59E3F1A4F00A, "CRC-64 check value");
    expect(checksum(.CRC64, "") == 0 && checksum(.CRC64, "a") == 0xCE73F427ACC0A99A, "CRC-64 of empty and a");
    expect(checksum(.CRC64, "ab") == 0x8DD7F7A401A658A && checksum(.CRC64, "ba") == 0x7C33C210E75D69B7, "CRC-64 depends on order");
    expect(checksum(.CRC64, "The quick brown fox jumps over the lazy dog") == 0xBCD8BB366D256116, "CRC-64 of a sentence");
    expect(to_hex(digest(.CRC64, "123456789")) == "62ec59e3f1a4f00a", "CRC-64 digest is big-endian");
    check_single_bits();

    // FNV-1a published vectors.
    expect(checksum(.FNV1A_32, "") == 0x811C9DC5 && checksum(.FNV1A_32, "a") == 0xE40C292C, "FNV-1a 32");
    expect(checksum(.FNV1A_32, "foobar") == 0xBF9CF968, "FNV-1a 32 of foobar");
    expect(checksum(.FNV1A_64, "") == 0xCBF29CE484222325 && checksum(.FNV1A_64, "a") == 0xAF63DC4C8601EC8C, "FNV-1a 64");
    expect(checksum(.FNV1A_64, "foobar") == 0x85944171F73967E8, "FNV-1a 64 of foobar");

    // xxHash with seed 0.
    expect(checksum(.XXH32, "") == 0x02CC5D05, "XXH32 of empty");
    expect(checksum(.XXH32, "abc") == 0x32D153FF, "XXH32 of abc");
    expect(checksum(.XXH64, "") == 0xEF46DB3751D8E999, "XXH64 of empty");
    expect(checksum(.XXH64, "abc") == 0x44BC2CF5AD770999, "XXH64 of abc");

    // The seed matters, and the result is the same for the same seed.
    expect(checksum(.XXH64, "abc", 1) != checksum(.XXH64, "abc"), "XXH64 seed changes the result");
    expect(checksum(.XXH64, "abc", 1) == checksum(.XXH64, "abc", 1), "XXH64 seeded twice");
    expect(checksum(.XXH32, "abc", 1) != checksum(.XXH32, "abc"), "XXH32 seed changes the result");

    // Streaming: every split of every length around the stripe sizes gives the one-shot result.
    for algorithm: Algorithm.[.CRC32, .CRC32C, .CRC64, .ADLER32, .XXH32, .XXH64, .FNV1A_32, .FNV1A_64] {
        check_splits(algorithm, 0);
        check_splits(algorithm, 1);
        check_splits(algorithm, 15);
        check_splits(algorithm, 16);
        check_splits(algorithm, 17);
        check_splits(algorithm, 31);
        check_splits(algorithm, 32);
        check_splits(algorithm, 33);
        check_splits(algorithm, 100);
        check_splits(algorithm, 5553);
    }

    // Continuing a value: the checksum of the second part, seeded with the first part's value, is the whole's.
    whole := pattern(300);

    defer array_free(whole);

    check_continues(.CRC32, whole);
    check_continues(.CRC32C, whole);
    check_continues(.CRC64, whole);
    check_continues(.ADLER32, whole);
    check_continues(.FNV1A_32, whole);
    check_continues(.FNV1A_64, whole);

    // Reference values for a patterned input (computed with an independent implementation).
    long := pattern(5553);

    defer array_free(long);

    expect(checksum(.CRC32, ([] u8).{ 100, long.data }) == 0xAA316B09, "CRC-32 of 100 patterned bytes");
    expect(checksum(.ADLER32, ([] u8).{ 100, long.data }) == 0xAEE02E87, "Adler-32 of 100 patterned bytes");
    expect(checksum(.CRC32, ([] u8).{ 5552, long.data }) == 0x25D4EE15, "CRC-32 of 5552 patterned bytes");
    expect(checksum(.ADLER32, ([] u8).{ 5552, long.data }) == 0x19DFCB3F, "Adler-32 of 5552 patterned bytes");
    expect(checksum(.ADLER32, long) == 0xE5F1CC12, "Adler-32 of 5553 patterned bytes");
    expect(checksum(.CRC32, long) == 0xA0205CE6, "CRC-32 of 5553 patterned bytes");

    // The fast hashes agree with the algorithm forms, and take the same keys in every form.
    expect(xxh64("abc") == checksum(.XXH64, "abc"), "xxh64 agrees with checksum");

    // The one-shot form and the running form agree at every length around the stripe size.
    for count: 0..70 {
        bytes := pattern(count);

        expect(xxh64(bytes) == checksum(.XXH64, bytes), tprint("xxh64 of % bytes agrees with checksum", count));
        array_free(bytes);
    }

    expect(fnv1a("abc") == checksum(.FNV1A_64, "abc"), "fnv1a agrees with checksum");
    expect(fx_hash("abc") == fx_hash(cast([] u8) "abc"), "fx_hash of a string and its bytes");
    expect(fx_hash(1) != fx_hash(2) && fx_hash(0) != fx_hash(1), "fx_hash tells integers apart");
    expect(fx_hash("") != fx_hash("a") && fx_hash("a") != fx_hash("aa"), "fx_hash tells lengths apart");
    expect(fx_hash(cast(s32) -1) == fx_hash(cast(s64) -1), "fx_hash of an integer does not depend on its width");

    // Low bits matter to a table: the low byte of sequential integers' hashes takes many values.
    seen: [256] bool;
    distinct := 0;

    for 0..255 {
        low := cast(int) (fx_hash(it) & 255);

        if !seen[low] distinct += 1;
        seen[low] = true;
    }

    expect(distinct > 150, "the low byte of fx_hash of 0 to 255 is well spread");
    expect(combine(1, 2) != combine(2, 1), "combine is ordered");

    if failures > 0 {
        print("% checks failed\n", failures);
        exit(1);
    }

    print("ok\n");
}

// The generator has a nonzero constant term, so no single-bit change can go undetected, at any position of a group of eight.
check_single_bits :: () {
    message := pattern(19);

    defer array_free(message);

    base := checksum(.CRC64, message);

    for *byte, position: message {
        for bit: 0..7 {
            byte.* ^= cast(u8) (1 << bit);
            expect(checksum(.CRC64, message) != base, tprint("CRC-64 sees bit % of byte %", bit, position));
            byte.* ^= cast(u8) (1 << bit);
        }
    }
}

check_continues :: ($A: Algorithm, whole: [] u8) {
    head := checksum(A, ([] u8).{ 120, whole.data });
    both := checksum(A, ([] u8).{ 180, whole.data + 120 }, head);

    expect(both == checksum(A, whole), tprint("% continues", A));
}

check_splits :: (algorithm: Algorithm, count: int) {
    data := pattern(count);

    defer array_free(data);

    expected: u64;

    // Dispatch on the enum value at run time through the compile-time form.
    if algorithm == {
        case .CRC32; expected = checksum(.CRC32, data);
        case .CRC32C; expected = checksum(.CRC32C, data);
        case .CRC64; expected = checksum(.CRC64, data);
        case .ADLER32; expected = checksum(.ADLER32, data);
        case .XXH32; expected = checksum(.XXH32, data);
        case .XXH64; expected = checksum(.XXH64, data);
        case .FNV1A_32; expected = checksum(.FNV1A_32, data);
        case .FNV1A_64; expected = checksum(.FNV1A_64, data);
        case; expect(false, "a checksum algorithm");
    }

    for cut: 0..count {
        got: u64;

        if algorithm == {
            case .CRC32; got = in_two(.CRC32, data, cut);
            case .CRC32C; got = in_two(.CRC32C, data, cut);
            case .CRC64; got = in_two(.CRC64, data, cut);
            case .ADLER32; got = in_two(.ADLER32, data, cut);
            case .XXH32; got = in_two(.XXH32, data, cut);
            case .XXH64; got = in_two(.XXH64, data, cut);
            case .FNV1A_32; got = in_two(.FNV1A_32, data, cut);
            case .FNV1A_64; got = in_two(.FNV1A_64, data, cut);
            case; expect(false, "a checksum algorithm");
        }

        expect(got == expected, tprint("% of % bytes split at %", algorithm, count, cut));
    }
}

in_two :: ($A: Algorithm, data: [] u8, cut: int) -> u64 {
    h := begin(A);

    update(*h, ([] u8).{ cut, data.data });
    update(*h, ([] u8).{ data.count - cut, data.data + cut });

    sum := finish(*h);
    value: u64;

    for sum.bytes value = (value << 8) | it;

    return value;
}
