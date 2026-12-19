// Turns the 36-character hyphenated text of a GUID, such as `00000000-0000-0000-c000-000000000046`, into a `GUID`. Any other text
// aborts the program.

Windows_Api :: #import "internal/bindings/windows-api/types";

guid_from_text :: (text: string) -> Windows_Api.GUID {
    if text.count != 36 abort_bad_guid();

    digits: [32] u8;
    at: s64 = 0;

    for i: 0..35 {
        c := text[i];

        if i == 8 || i == 13 || i == 18 || i == 23 {
            if c != #char "-" abort_bad_guid();
        } else {
            digits[at] = hex_digit_value(c);
            at += 1;
        }
    }

    result: Windows_Api.GUID;
    for i: 0..7 result.Data1 = (result.Data1 << 4) | cast(u32) digits[i];
    for i: 8..11 result.Data2 = (result.Data2 << 4) | cast(u16) digits[i];
    for i: 12..15 result.Data3 = (result.Data3 << 4) | cast(u16) digits[i];
    for i: 0..7 result.Data4[i] = (digits[16 + 2 * i] << 4) | digits[17 + 2 * i];

    return result;
}

#scope_file
libc :: #library,system "c"; @native(external)
abort_bad_guid :: () #foreign libc "abort"; @Exits

hex_digit_value :: (c: u8) -> u8 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;
    if c >= #char "A" && c <= #char "F" return c - #char "A" + 10;

    abort_bad_guid();

    return 0;
}
