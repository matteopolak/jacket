#import "Basic";

// Literal text of every length up to a few words, with a directive or an escaped percent at every place in it, starting at
// every alignment.
main :: () {
    storage: [48] u8;

    for start: 0..7 for count : 1..26 for place : 0..count - 1 {
        format := string.{ count, storage.data + start };
        for 0..count - 1 format[it] = cast(u8) (#char "a" + it % 26);

        format[place] = #char "%";
        expected := tprint("%1<>%2", string.{ place, format.data }, string.{ count - place - 1, format.data + place + 1 });

        assert(tprint(format, "<>") == expected);

        format[place] = 31;
        escaped := copy_temporary_string(format);
        escaped[place] = #char "%";
        assert(tprint(format) == escaped);

        reset_temporary_storage();
    }

    // Bytes next to the two that matter, and the ones that carry into their neighbours.
    odd := "\x00\x1e\x20\x24\x26\x80\xa5\x9f\xff\x01\x00\x00\x7f\xfe\xdf\xe5";

    assert(tprint(odd) == odd);
    assert(tprint("\x00\x00\x00\x00\x00\x00\x00%\x00", 1) == "\x00\x00\x00\x00\x00\x00\x001\x00");

    // Text longer than a builder's own buffer.
    long := talloc_string(10000);

    memset(long.data, #char "x", long.count);
    long[9998] = #char "%";
    result := tprint(long, "ab");

    assert(result.count == 10001 && result[9997] == #char "x" && result[9998] == #char "a" && result[10000] == #char "x");

    print("ok\n");
}

// Cites: [@jblow-stream-2025-03-17-documentholio, 0:24:18], [@jblow-stream-2022-02-24-compilermas, 0:14:31]
//= stdout
//| ok
