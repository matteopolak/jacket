// Ours: ZIP entries keep their modification time, in the DOS date and time and in the extended timestamp field.
#import "Basic";
#import "Extensions/Archive";

// 2023-11-14 22:13:21 UTC as a DOS date and time, which hold even seconds only.
STAMP :: 1700000001;
DOS_DATE :: (43 << 9) | (11 << 5) | 14;
DOS_TIME :: (22 << 11) | (13 << 5) | 10;

u16_at :: (bytes: [] u8, at: s64) -> s64 {
    return cast(s64) bytes[at] | ((cast(s64) bytes[at + 1]) << 8);
}

central_header :: (bytes: [] u8) -> s64 {
    for 0..bytes.count - 4 if bytes[it] == #char "P" && bytes[it + 1] == #char "K" && bytes[it + 2] == 1 && bytes[it + 3] == 2 return it;

    return -1;
}

read_back :: (bytes: [] u8) -> float64 {
    archive, error := read_archive(bytes, .ZIP);

    defer free(*archive);
    assert(error.kind == .NONE && archive.entries.count == 1, "%", error);

    return archive.entries[0].mtime;
}

written :: (mtime: s64) -> [] u8 {
    items := Archive_Item.[.{ name = "a.txt", data = cast([] u8) "hi", mtime = mtime }];
    bytes, error := encode_archive(items, .ZIP);

    assert(error.kind == .NONE, "%", error);

    return bytes;
}

main :: () {
    // To the second, from the extended timestamp; before 1980 too.
    for s64.[STAMP, 1, -5, 0] {
        bytes := written(it);

        defer free(bytes.data);
        assert(read_back(bytes) == cast(float64) it, "mtime % reads back as %", it, read_back(bytes));
    }

    bytes := written(STAMP);

    defer free(bytes.data);
    central := central_header(bytes);

    assert(u16_at(bytes, 10) == DOS_TIME && u16_at(bytes, 12) == DOS_DATE);
    assert(u16_at(bytes, central + 12) == DOS_TIME && u16_at(bytes, central + 14) == DOS_DATE);

    // Without the extended field the DOS date and time are what there is, read as UTC.
    plain := written(0);

    defer free(plain.data);
    central = central_header(plain);
    plain[central + 12] = DOS_TIME & 0xff;
    plain[central + 13] = DOS_TIME >> 8;
    plain[central + 14] = DOS_DATE & 0xff;
    plain[central + 15] = DOS_DATE >> 8;
    assert(read_back(plain) == STAMP - 1);

    // Past what both fields hold.
    items := Archive_Item.[.{ name = "a.txt", mtime = 1 << 33 }];
    _, error := encode_archive(items, .ZIP);

    assert(error.kind == .UNSUPPORTED);
    print("ok\n");
}

//= stdout
//| ok
