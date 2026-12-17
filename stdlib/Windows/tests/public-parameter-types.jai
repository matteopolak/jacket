// test: only(.WINDOWS)
// Parameters take the forms public code gives them: a flags member by its name, an integer where the metadata names
// an enum, and the 64-bit offset of an `OVERLAPPED`. Each call gets null handles, so it fails without side effects.
#import "Basic";
W :: #import "Windows";

main :: () {
    // A flags enum is written by member (`.SRCCOPY`), and the C name still converts.
    assert(W.BitBlt(null, 0, 0, 1, 1, null, 0, 0, .SRCCOPY) == W.FALSE);
    assert(W.BitBlt(null, 0, 0, 1, 1, null, 0, 0, W.SRCCOPY) == 0);
    assert(W.StretchBlt(null, 0, 0, 1, 1, null, 0, 0, 1, 1, .SRCCOPY) == .FALSE);
    assert(W.StretchDIBits(null, 0, 0, 1, 1, 0, 0, 1, 1, null, null, W.DIB_RGB_COLORS, W.SRCCOPY) == 0);

    // `ROP` is the type of a raster operation.
    operation_code: W.ROP = .SRCCOPY;

    assert(W.BitBlt(null, 0, 0, 1, 1, null, 0, 0, operation_code) == .FALSE);

    // `Creation_Flags` names the flags of a process; members, C names and zero all convert to it.
    startup: W.STARTUPINFOA;
    info: W.PROCESS_INFORMATION;
    flags: W.Creation_Flags = .CREATE_SUSPENDED | .CREATE_NO_WINDOW;

    assert(!W.CreateProcessA(null, null, null, null, .FALSE, flags, null, null, *startup, *info));
    assert(!W.CreateProcessA(null, null, null, null, .FALSE, .CREATE_NEW_CONSOLE, null, null, *startup, *info));
    assert(!W.CreateProcessA(null, null, null, null, .FALSE, W.CREATE_NO_WINDOW | W.CREATE_SUSPENDED, null, null, *startup, *info));
    assert(!W.CreateProcessA(null, null, null, null, .FALSE, 0, null, null, *startup, *info));

    // A disposition and a show command of integer type pass as they are.
    keep := false;
    disposition := ifx keep cast(u32) W.OPEN_ALWAYS else W.CREATE_ALWAYS;
    handle := W.CreateFileW(null, W.GENERIC_READ, W.FILE_SHARE_READ, creation = disposition);

    assert(handle == W.INVALID_HANDLE_VALUE);
    assert(W.ShowWindow(null, cast(s32) ifx keep then W.SW_SHOWNOACTIVATE else W.SW_HIDE) == 0);

    // An `OVERLAPPED` holds one 64-bit offset over its two halves.
    operation: W.OVERLAPPED;

    operation.Offset64 = 0x1_0000_0002;
    assert(operation.Offset == 2 && operation.OffsetHigh == 1);
    print("ok\n");
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0
