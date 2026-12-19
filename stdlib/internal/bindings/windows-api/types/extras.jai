// Written by hand beside the generated declarations: names for the types the generator maps to built-ins, what an
// operator on the records of this part has to be declared with, the type of a system error code and the device
// interface identifiers that the input code names.

DWORD :: u32;
WORD :: u16;
size_t :: u64;
REFGUID :: *GUID;
REFIID :: *IID;

// guiddef.h: two GUIDs are equal when all 16 bytes are, as its C++ `operator==` compares them. A pointer to a GUID, such
// as an event's provider id, compares with a GUID value too.
// Sources: [@creikey/fastcord, src/platform/platform_windows.jai:1222]
operator == :: inline (a: GUID, b: GUID) -> bool {
    if a.Data1 != b.Data1 || a.Data2 != b.Data2 || a.Data3 != b.Data3 return false;
    for a.Data4 if it != b.Data4[it_index] return false;
    return true;
}

// Compares the GUID `a` points to with `b`.
// Sources: [@creikey/fastcord, src/platform/platform_windows.jai:1222]
operator == :: inline (a: *GUID, b: GUID) -> bool #symmetric {
    return a.* == b;
}

// `OS_Error_Code` is the type of a system error code: the `u32` that `GetLastError` returns.
OS_Error_Code :: u32;

// The HID device interface class, {4D1E55B2-F16F-11CF-88CB-001111000030}.
GUID_DEVINTERFACE_HID :: GUID.{ 0x4d1e55b2, 0xf16f, 0x11cf, .[0x88, 0xcb, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30] };

// The identifier of an Xbox controller's device interface, as the controller's driver publishes it.
XBOX_GUID :: GUID.{ 0xec87f1e3, 0xc13b, 0x4100, .[0xb5, 0xf7, 0x8b, 0x84, 0xd5, 0x42, 0x60, 0xcb] };
