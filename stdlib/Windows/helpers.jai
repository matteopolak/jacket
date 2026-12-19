// Written by hand beside the generated declarations: the timeout constant, GUID parsing, the success tests of an
// `HRESULT`, and the C runtime and ntdll entry points that no pinned header declares. The names for built-in types, the
// cursor identifiers and the device interface GUIDs sit in the parts that use them (`types/extras.jai`,
// `user/extras.jai`).

// `WIN_TIMEOUT_INFINITE` is the timeout that never ends, `INFINITE`, for waits such as `GetQueuedCompletionStatus`.
//
// ```jai,only(windows)
// assert(WIN_TIMEOUT_INFINITE == 0xffff_ffff);
// ```
WIN_TIMEOUT_INFINITE :: INFINITE;

// The GUID that `text` spells in registry form, `XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX` in hex digits of either case,
// with or without the surrounding braces. The second result is false, and the GUID zero, when the text is not one.
//
// ```jai,only(windows)
// FOLDERID_Fonts :: #run uid("FD228CB7-AE11-4AE3-864C-16F3910AB8FE");
// ```
uid :: (text: string) -> GUID, valid: bool {
    text := text;
    if text.count == 38 && text[0] == #char "{" && text[37] == #char "}" text = .{ 36, text.data + 1 };
    if text.count != 36 return .{}, false;

    digits: [32] u8;
    count := 0;

    for character, index: text {
        if index == 8 || index == 13 || index == 18 || index == 23 {
            if character != #char "-" return .{}, false;
            continue;
        }

        if character >= #char "0" && character <= #char "9" digits[count] = character - #char "0";
        else if character >= #char "a" && character <= #char "f" digits[count] = character - #char "a" + 10;
        else if character >= #char "A" && character <= #char "F" digits[count] = character - #char "A" + 10;
        else return .{}, false;

        count += 1;
    }

    hex :: (digits: [] u8) -> u64 {
        value: u64;
        for digits value = (value << 4) | it;
        return value;
    }

    result: GUID;
    result.Data1 = cast(u32) hex(.{ 8, digits.data });
    result.Data2 = cast(u16) hex(.{ 4, digits.data + 8 });
    result.Data3 = cast(u16) hex(.{ 4, digits.data + 12 });
    for *result.Data4 it.* = cast(u8) hex(.{ 2, digits.data + 16 + 2 * it_index });

    return result, true;
}

FAILED :: inline (hr: HRESULT) -> bool {
    return hr < 0;
}

SUCCEEDED :: inline (hr: HRESULT) -> bool {
    return hr >= 0;
}

// The flags the MSVC scalar deleting destructor takes: whether it frees the object, and whether the
// object is an array.
Msvc_Destructor_Flags :: enum_flags u32 {
    NONE :: 0;
    FREE_MEMORY :: 1;
    ARRAY_DESTRUCTOR :: 2;
}

// process.h
_beginthreadex :: (_Security: *void, _StackSize: u32, _StartAddress: *void, _ArgList: *void, _InitFlag: u32, _ThrdAddr: *s32) -> *u32 #foreign Crt;

_endthreadex :: (return_code: u32) #foreign Crt;

// stdlib.h
getenv :: (_VarName: *u8) -> *u8 #c_call #foreign Crt;

_wgetenv :: (_VarName: *u16) -> *u16 #c_call #foreign Crt;

#scope_file
Crt :: #library,system "ucrt"; @native(external)
