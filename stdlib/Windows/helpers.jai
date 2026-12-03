// Written by hand beside the generated declarations: the constants the headers spell as pointer casts,
// names for types the generator maps to built-ins, the COM base interface the hand-written COM modules
// build on, and the C runtime and ntdll entry points that no pinned header declares.

DWORD :: u32;
WORD :: u16;
size_t :: u64;
REFGUID :: *GUID;
REFIID :: *IID;

// `OS_Error_Code` is the type of a system error code, so one cannot be mixed up with another integer.
OS_Error_Code :: #type,isa u32;

// winuser.h: MAKEINTRESOURCEW of the cursor identifiers, and the sentinel window handles.
IDC_ARROW :: cast(*u16) 32512;
IDC_HAND :: cast(*u16) 32649;

INVALID_HANDLE_VALUE :: cast(HANDLE) -1;

DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 :: cast(DPI_AWARENESS_CONTEXT) -4;

// The HID device interface class, {4D1E55B2-F16F-11CF-88CB-001111000030}.
GUID_DEVINTERFACE_HID :: GUID.{ 0x4d1e55b2, 0xf16f, 0x11cf, .[0x88, 0xcb, 0x00, 0x11, 0x11, 0x00, 0x00, 0x30] };

// The identifier of an Xbox controller's device interface, as the controller's driver publishes it.
XBOX_GUID :: GUID.{ 0xec87f1e3, 0xc13b, 0x4100, .[0xb5, 0xf7, 0x8b, 0x84, 0xd5, 0x42, 0x60, 0xcb] };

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

#scope_file
Crt :: #library,system "ucrt"; @native(external)
