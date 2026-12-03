// test: only(.WINDOWS)
#import "Basic";
#import "String";

// UTF-8 output against a real Windows console (#91). A console set to code page 437 must still show
// the characters, because the runtime writes it UTF-16; a pipe must get the bytes unchanged.
#if OS == .WINDOWS {
    W :: #import "Windows";

    host :: #library,system "kernel32";
    SetStdHandle :: (which: u32, handle: W.HANDLE) -> W.BOOL #foreign host;
    GetConsoleOutputCP :: () -> u32 #foreign host;
    CreateConsoleScreenBuffer :: (access: u32, share: u32, attributes: *void, flags: u32, reserved: *void) -> W.HANDLE #foreign host;
    // `origin` is a COORD, x in the low half and y in the high half.
    ReadConsoleOutputCharacterW :: (handle: W.HANDLE, characters: *u16, length: u32, origin: u32, read: *u32) -> W.BOOL #foreign host;

    // Each string is one write, so the split and broken characters cross write boundaries.
    PIECES :: string.["\xe2\x94\x8c\xe2\x94\x80 ok", "\xe2\x94", "\x80", "a\xffb", "\xe2\x94", "z", "\xc3\xa9", " \xe2\x94\x80 \xc3\xa9 \xe2\x9c\x93"];

    write_pieces :: () {
        for PIECES write_string(it);
    }

    console_cells :: () -> [..] u16 {
        console := CreateConsoleScreenBuffer(0xc0000000, 3, null, 1, null);

        assert(console != W.INVALID_HANDLE_VALUE, "no console screen buffer is available");
        defer W.CloseHandle(console);

        original := W.GetStdHandle(W.STD_OUTPUT_HANDLE);

        SetStdHandle(W.STD_OUTPUT_HANDLE, console);
        write_pieces();
        SetStdHandle(W.STD_OUTPUT_HANDLE, original);

        cells: [32] u16;
        read: u32;

        assert(ReadConsoleOutputCharacterW(console, cells.data, cells.count, 0, *read) != 0, "could not read the console cells");

        result: [..] u16;
        for 0..read - 1 array_add(*result, cells[it]);
        while result.count && result[result.count - 1] == #char " " result.count -= 1;

        return result;
    }

    pipe_bytes :: () -> string {
        reader, writer: W.HANDLE;

        assert(W.CreatePipe(*reader, *writer, null, 0) != 0, "could not create a pipe");
        defer W.CloseHandle(reader);

        original := W.GetStdHandle(W.STD_OUTPUT_HANDLE);

        SetStdHandle(W.STD_OUTPUT_HANDLE, writer);
        write_pieces();
        SetStdHandle(W.STD_OUTPUT_HANDLE, original);
        W.CloseHandle(writer);

        builder: String_Builder;

        while true {
            buffer: [256] u8;
            count: u32;

            if W.ReadFile(reader, buffer.data, buffer.count, *count, null) == 0 || count == 0 break;
            append(*builder, buffer.data, count);
        }

        return builder_to_string(*builder);
    }

    main :: () {
        attached := W.GetStdHandle(W.STD_OUTPUT_HANDLE);

        W.AllocConsole();

        page := GetConsoleOutputCP();

        W.SetConsoleOutputCP(437);
        defer W.SetConsoleOutputCP(page);

        cells := console_cells();

        defer array_free(cells);

        // ┌─ ok─a�b�zé ─ é ✓
        expected :: u16.[0x250c, 0x2500, #char " ", #char "o", #char "k", 0x2500, #char "a", 0xfffd, #char "b", 0xfffd, #char "z", 0xe9, #char " ", 0x2500, #char " ", 0xe9, #char " ", 0x2713];

        same := cells.count == expected.count;

        for expected if same && cells[it_index] != it same = false;

        assert(same, "console cells: %", formatted_cells(cells));

        bytes := pipe_bytes();

        defer free(bytes);

        joined := join(..PIECES);

        defer free(joined);

        assert(bytes == joined, "pipe bytes changed: %", cast([] u8) bytes);
        SetStdHandle(W.STD_OUTPUT_HANDLE, attached);
        print("ok\n");
    }

    formatted_cells :: (cells: [] u16) -> string {
        builder: String_Builder;
        for cells print_to_builder(*builder, "% ", formatInt(it, base = 16));
        return builder_to_string(*builder,, temp);
    }
} else {
    main :: () {
        print("ok\n");
    }
}
