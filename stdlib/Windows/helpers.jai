// Written by hand beside the generated declarations: the constants the headers spell as pointer casts,
// names for types the generator maps to built-ins, the COM base interface the hand-written COM modules
// build on, and the C runtime and ntdll entry points that no pinned header declares.

DWORD :: u32;
WORD :: u16;
size_t :: u64;
REFGUID :: *GUID;
REFIID :: *IID;

// The timeout that never expires; the header's unsigned literal, so a variable made from it is a `u32` like the timeout parameters.
INFINITE: u32 : 0xffffffff;

// `OS_Error_Code` is the type of a system error code, so one cannot be mixed up with another integer.
OS_Error_Code :: #type,isa u32;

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
