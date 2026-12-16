// Results as hex text and back.

// The result as lowercase hex (`upper` for capitals), in temporary storage.
//
// ```jai
// #import "Extensions/Digest";
// assert(to_hex(digest(.CRC32, "123456789")) == "cbf43926");
// assert(to_hex(digest(.CRC32, "123456789"), upper = true) == "CBF43926");
// ```
to_hex :: (sum: Sum($N), upper := false) -> string {
    text: string;

    text.count = 2 * N;
    text.data = talloc(2 * N);

    write_hex(sum, .{ 2 * N, text.data }, upper);

    return text;
}

// Hex into your buffer; `false` if it does not fit (`2 * N` bytes are needed).
//
// ```jai
// #import "Extensions/Digest";
// buffer: [8] u8;
// assert(write_hex(digest(.CRC32, "123456789"), buffer));
// assert(cast(string) ([] u8).{ 8, buffer.data } == "cbf43926");
// small: [7] u8;
// assert(!write_hex(digest(.CRC32, "123456789"), small));
// ```
write_hex :: (sum: Sum($N), into: [] u8, upper := false) -> bool {
    if into.count < 2 * N return false;

    letters := ifx upper then "0123456789ABCDEF" else "0123456789abcdef";

    for 0..N - 1 {
        into[it * 2] = letters[sum.bytes[it] >> 4];
        into[it * 2 + 1] = letters[sum.bytes[it] & 15];
    }

    return true;
}

// The result written by `to_hex`, in either case. Strict: exactly `2 * N` characters, hex digits only.
//
// ```jai
// #import "Extensions/Digest";
// sum, ok := from_hex(Crc32_Sum, "CBF43926");
// assert(ok && sum.bytes[0] == 0xCB && sum.bytes[3] == 0x26);
// _, short := from_hex(Crc32_Sum, "cbf439");
// assert(!short);
// _, bad := from_hex(Crc32_Sum, "cbf4392g");
// assert(!bad);
// ```
from_hex :: ($S: Type, text: string) -> S, bool {
    sum: S;
    count := sum.bytes.count;

    if text.count != 2 * count return sum, false;

    for 0..count - 1 {
        high := hex_value(text[it * 2]);
        low := hex_value(text[it * 2 + 1]);

        if high < 0 || low < 0 {
            none: S;
            return none, false;
        }

        sum.bytes[it] = cast(u8) (high * 16 + low);
    }

    return sum, true;
}

#scope_module

hex_value :: (c: u8) -> s64 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;
    if c >= #char "A" && c <= #char "F" return c - #char "A" + 10;

    return -1;
}
