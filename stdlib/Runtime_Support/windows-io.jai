#scope_module
// Writes to standard output (fd 1) or standard error (fd 2). A console gets the text as UTF-16
// through WriteConsoleW, so UTF-8 shows whatever code page the console uses; a character cut
// between two writes is held back until the next one completes it, and invalid bytes show as
// U+FFFD. Anything else (a pipe, a file) gets the bytes unchanged through WriteFile, which also
// avoids the CRT's text-mode translation and its 32-bit counts. Returns the bytes taken, or -1.
c_write :: (fd: s32, data: *u8, count: u64) -> s64 #no_context {
    if count > 0x7fffffffffffffff return -1;

    identifier: u32 = Windows_Api.STD_OUTPUT_HANDLE;
    if fd == 2 identifier = Windows_Api.STD_ERROR_HANDLE;
    else if fd != 1 return -1;

    handle := GetStdHandle(identifier);
    if !handle || handle == Windows_Api.INVALID_HANDLE_VALUE return -1;

    mode: u32;
    if Windows_Api.GetConsoleMode(handle, *mode) != 0 return console_write(handle, *console_decoders[fd - 1], data, cast(s64) count);

    chunk := count;
    if chunk > 0x7fffffff chunk = 0x7fffffff;

    written: u32;
    if WriteFile(handle, data, cast(u32) chunk, *written, null) == 0 return -1;

    return cast(s64) written;
}

windows_debug_break :: () #no_context {
    Windows_Api.DebugBreak();
}

#scope_file
Windows_Api :: #import "internal/bindings/windows-api";
Utf16 :: #import "internal/runtime/utf16-stream";

// Declared here, not taken from the generated bindings, so each carries the note the linter reads
// to see standard output being written.
kernel32 :: #system_library "kernel32"; @native(external)
GetStdHandle :: (identifier: u32) -> Windows_Api.HANDLE #foreign kernel32; @ReturnsStandardHandle
WriteFile :: (handle: Windows_Api.HANDLE, buffer: *void, count: u32, written: *u32, overlapped: *void) -> Windows_Api.BOOL #foreign kernel32; @WritesOutput(0)
WriteConsoleW :: (hConsoleOutput: Windows_Api.HANDLE, lpBuffer: *u16, nNumberOfCharsToWrite: u32, lpNumberOfCharsWritten: *u32, lpReserved: *void) -> Windows_Api.BOOL #foreign kernel32; @WritesOutput(0)

// The character each standard stream has half written, for stdout and stderr.
console_decoders: [2] Utf16.Utf8_To_Utf16;

// The UTF-16 units one console write converts at most.
CONSOLE_UNITS :: 4096;

// Converts what fits of `data` and writes all of it to the console; returns the bytes taken.
console_write :: (handle: Windows_Api.HANDLE, decoder: *Utf16.Utf8_To_Utf16, data: *u8, count: s64) -> s64 #no_context {
    wide: [CONSOLE_UNITS] u16 = ---;
    consumed, units := Utf16.utf8_to_utf16(decoder, data, count, wide.data, wide.count);

    done := 0;

    while done < units {
        written: u32;

        if WriteConsoleW(handle, wide.data + done, cast(u32) (units - done), *written, null) == 0 || written == 0 return -1;

        done += written;
    }

    return consumed;
}
