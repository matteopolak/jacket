// What Win32's file and text calls say about offsets, access rights and buffers that are too small.
#import "Basic";
#import "Windows";

failures: s64;

expect :: (what: string, got: s64, want: s64) {
    if got == want return;
    failures += 1;
    print("%: % instead of %\n", what, got, want);
}

expect :: (what: string, got: string, want: string) {
    if got == want return;
    failures += 1;
    print("%: '%' instead of '%'\n", what, got, want);
}

wide :: (text: string) -> *u16 {
    units := NewArray(text.count + 1, u16);
    for 0..text.count - 1 units[it] = text[it];
    return units.data;
}

path: *u16;

open :: (access: u32, creation: u32) -> HANDLE {
    return CreateFileW(path, access, 0, null, creation, FILE_ATTRIBUTE_NORMAL);
}

write :: (file: HANDLE, text: string, at: *OVERLAPPED = null) -> s64 {
    count: u32;
    if !WriteFile(file, text.data, cast(u32) text.count, *count, at) return -1;
    return count;
}

read :: (file: HANDLE, room: u32, at: *OVERLAPPED = null) -> string {
    count: u32;
    buffer := NewArray(room, u8);
    if !ReadFile(file, buffer.data, room, *count, at) return "failed";
    return string.{ count, buffer.data };
}

contents :: () -> string {
    file := open(GENERIC_READ, OPEN_EXISTING);
    defer CloseHandle(file);
    return read(file, 64);
}

offsets :: () {
    file := open(GENERIC_READ | GENERIC_WRITE, CREATE_ALWAYS);

    expect("write", write(file, "0123456789"), 10);

    at: OVERLAPPED;
    at.Offset = 2;
    expect("write at 2", write(file, "XY", *at), 2);
    expect("bytes written at 2", xx at.InternalHigh, 2);
    // The offset moves the position of a file that is not open for overlapped use.
    expect("the write after it", write(file, "Z"), 1);

    at.Offset = 5;
    expect("read at 5", read(file, 3, *at), "567");
    expect("the read after it", read(file, 64), "89");

    at.Offset = 10;
    SetLastError(0);
    expect("read at the end", read(file, 3, *at), "failed");
    expect("its error", xx GetLastError(), ERROR_HANDLE_EOF);
    expect("a plain read at the end", read(file, 3), "");

    // Both halves of the offset at their largest: the end of the file.
    at.Offset = 0xFFFF_FFFF;
    at.OffsetHigh = 0xFFFF_FFFF;
    expect("write at the end", write(file, "!", *at), 1);
    CloseHandle(file);
    expect("the file", contents(), "01XYZ56789!");
}

access_rights :: () {
    file := open(FILE_APPEND_DATA, OPEN_EXISTING);

    expect("append", write(file, "END"), 3);
    at: OVERLAPPED;

    expect("append with an offset", write(file, ".", *at), 1);
    CloseHandle(file);
    expect("the file after appending", contents(), "01XYZ56789!END.");

    file = open(FILE_WRITE_DATA, OPEN_EXISTING);
    expect("write with FILE_WRITE_DATA", write(file, "ab"), 2);
    CloseHandle(file);

    file = open(FILE_READ_DATA, OPEN_EXISTING);
    expect("read with FILE_READ_DATA", read(file, 4), "abXY");
    CloseHandle(file);

    SetLastError(0);
    expect("truncating without the right to write", xx (open(GENERIC_READ, TRUNCATE_EXISTING) == INVALID_HANDLE_VALUE), 1);
    expect("its error", xx GetLastError(), ERROR_INVALID_PARAMETER);

    for u32.[CREATE_ALWAYS, OPEN_ALWAYS] {
        file = open(GENERIC_READ, it);
        expect("reading a file made anew", xx (file != INVALID_HANDLE_VALUE), 1);
        expect("which is empty", read(file, 4), "");
        CloseHandle(file);
    }

    DeleteFileW(path);

    for u32.[CREATE_ALWAYS, OPEN_ALWAYS, CREATE_NEW] {
        file = open(GENERIC_READ, it);
        expect("reading a file that did not exist", xx (file != INVALID_HANDLE_VALUE), 1);
        expect("which is empty too", read(file, 4), "");
        CloseHandle(file);
        DeleteFileW(path);
    }
}

short_buffers :: () {
    units: [2] u16;

    SetLastError(0);
    expect("wide text", MultiByteToWideChar(CP_UTF8, 0, "hello".data, 5, units.data, units.count), 0);
    expect("its error", xx GetLastError(), ERROR_INSUFFICIENT_BUFFER);

    bytes: [2] u8;

    SetLastError(0);
    expect("narrow text", WideCharToMultiByte(CP_UTF8, 0, path, 5, bytes.data, bytes.count, null, null), 0);
    expect("its error", xx GetLastError(), ERROR_INSUFFICIENT_BUFFER);
}

#run {
    path = wide(tprint("%windows-files.txt", #filepath));
    offsets();
    access_rights();
    short_buffers();
    assert(failures == 0, "% differ", failures);
}

main :: () {}
