// XXH3-64 against the values the xxHash project publishes: the sanity check's buffer at lengths across every size class
// (`cli/xsum_sanity_check.c`), and the empty key, "a" and the long inputs of the Python binding's tests.
#import "Basic";
#import "Extensions/Digest";

failures := 0;

expect :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;

    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

// The buffer the xxHash sanity check hashes: a multiplicative generator, high byte of each state.
sanity_buffer :: (count: int) -> [] u8 {
    data := NewArray(count, u8);
    state: u64 = 2654435761;

    for 0..count - 1 {
        data[it] = cast(u8) (state >> 56);
        state *= 11400714785074694797;
    }

    return data;
}

check_sanity :: (count: int, expected: u64) {
    data := sanity_buffer(count);
    defer array_free(data);

    expect(xxh3(data) == expected, tprint("sanity buffer of % bytes", count));
}

published :: () {
    expect(xxh3("") == 0x2D06800538D394C2, "empty");
    expect(xxh3("a") == 16629034431890738719, "a");

    repeated := NewArray(241, u8);
    for 0..240 repeated[it] = #char "a";

    expect(xxh3(repeated) == 17784696633448601904, "241 a");
    array_free(repeated);

    repeated = NewArray(1024, u8);
    for 0..1023 repeated[it] = #char "a";

    expect(xxh3(repeated) == 5358556820880783900, "1024 a");
    array_free(repeated);

    cycle := NewArray(1024, u8);
    for 0..1023 cycle[it] = cast(u8) (it & 255);

    expect(xxh3(cycle) == 12137474952470826274, "0..255 four times");
    array_free(cycle);

    zeros := NewArray(65536, u8);

    expect(xxh3(zeros) == 3725042947095682218, "65536 zeros");
    array_free(zeros);
}

sanity :: () {
    check_sanity(0, 0x2D06800538D394C2);
    check_sanity(1, 0xC44BDFF4074EECDB);
    check_sanity(6, 0x27B56A84CD2D7325);
    check_sanity(12, 0xA713DAF0DFBB77E7);
    check_sanity(24, 0xA3FE70BF9D3510EB);
    check_sanity(48, 0x397DA259ECBA1F11);
    check_sanity(80, 0xBCDEFBBB2C47C90A);
    check_sanity(195, 0xCD94217EE362EC3A);
    check_sanity(403, 0xCDEB804D65C6DEA4);
    check_sanity(512, 0x617E49599013CB6B);
    check_sanity(2048, 0xDD59E2C3A5F038E0);
    check_sanity(2099, 0xC6B9D9B3FC9AC765);
    check_sanity(2240, 0x6E73A90539CF2948);
    check_sanity(2367, 0xCB37AEB9E5D361ED);
}

forms_agree :: () {
    bytes := sanity_buffer(40);

    defer array_free(bytes);

    text := string.{ bytes.count, bytes.data };

    expect(xxh3(text) == xxh3(bytes), "string and bytes");
    expect(xxh3(cast(u64) 7) == xxh3(cast([] u8) u8.[7, 0, 0, 0, 0, 0, 0, 0]), "integer is its eight bytes");
}

main :: () {
    published();
    sanity();
    forms_agree();

    if failures == 0 print("ok\n");
}

//= stdout
//| ok
