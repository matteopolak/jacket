// Written by hand beside the generated declarations: the constants the headers spell as pointer casts,
// names for types the generator maps to built-ins, GUID comparison and parsing, the COM base interface the
// hand-written COM modules build on, and the C runtime and ntdll entry points that no pinned header declares.

DWORD :: u32;
WORD :: u16;
size_t :: u64;
REFGUID :: *GUID;
REFIID :: *IID;

// `OS_Error_Code` is the type of a system error code: the `u32` that `GetLastError` returns.
OS_Error_Code :: u32;

// `WIN_TIMEOUT_INFINITE` is the timeout that never ends, `INFINITE`, for waits such as `GetQueuedCompletionStatus`.
//
// ```jai,only(windows)
// assert(WIN_TIMEOUT_INFINITE == 0xffff_ffff);
// ```
WIN_TIMEOUT_INFINITE :: INFINITE;

// winuser.h: MAKEINTRESOURCEW of the cursor identifiers.
IDC_ARROW :: cast(*u16) 32512;
IDC_IBEAM :: cast(*u16) 32513;
IDC_WAIT :: cast(*u16) 32514;
IDC_CROSS :: cast(*u16) 32515;
IDC_UPARROW :: cast(*u16) 32516;
IDC_SIZE :: cast(*u16) 32640;
IDC_ICON :: cast(*u16) 32641;
IDC_SIZENWSE :: cast(*u16) 32642;
IDC_SIZENESW :: cast(*u16) 32643;
IDC_SIZEWE :: cast(*u16) 32644;
IDC_SIZENS :: cast(*u16) 32645;
IDC_SIZEALL :: cast(*u16) 32646;
IDC_NO :: cast(*u16) 32648;
IDC_HAND :: cast(*u16) 32649;
IDC_APPSTARTING :: cast(*u16) 32650;
IDC_HELP :: cast(*u16) 32651;
IDC_PIN :: cast(*u16) 32671;
IDC_PERSON :: cast(*u16) 32672;

// The HID device interface class, {4D1E55B2-F16F-11CF-88CB-001111000030}.
GUID_DEVINTERFACE_HID :: GUID.{ 0x4d1e55b2, 0xf16f, 0x11cf, .[0x88, 0xcb, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30] };

// The identifier of an Xbox controller's device interface, as the controller's driver publishes it.
XBOX_GUID :: GUID.{ 0xec87f1e3, 0xc13b, 0x4100, .[0xb5, 0xf7, 0x8b, 0x84, 0xd5, 0x42, 0x60, 0xcb] };

// guiddef.h: two GUIDs are equal when all 16 bytes are, as its C++ `operator==` compares them. A pointer to a GUID, such
// as an event's provider id, compares with a GUID value too.
operator == :: inline (a: GUID, b: GUID) -> bool {
    if a.Data1 != b.Data1 || a.Data2 != b.Data2 || a.Data3 != b.Data3 return false;
    for a.Data4 if it != b.Data4[it_index] return false;
    return true;
}

operator == :: inline (a: *GUID, b: GUID) -> bool #symmetric {
    return a.* == b;
}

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

// The COM base interface: its table is `vtable` and its slots are `#cpp_method`s. The layout is the one
// of the header's `IUnknown`.
IUnknown :: struct {
    vtable: *IUnknown_VTable;
}

IUnknown_VTable :: struct {
    QueryInterface: (this: *IUnknown, riid: *IID, ppvObject: **void) -> HRESULT #cpp_method;
    AddRef: (this: *IUnknown) -> u32 #cpp_method;
    Release: (this: *IUnknown) -> u32 #cpp_method;
}

vtable :: (obj: *IUnknown) -> *IUnknown_VTable {
    return obj.vtable;
}

IUnknown_QueryInterface :: inline (this: *IUnknown, riid: *IID, ppvObject: **void) -> HRESULT {
    return this.vtable.QueryInterface(this, riid, ppvObject);
}

IUnknown_AddRef :: inline (this: *IUnknown) -> u32 {
    return this.vtable.AddRef(this);
}

IUnknown_Release :: inline (this: *IUnknown) -> u32 {
    return this.vtable.Release(this);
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
