// Written by hand beside the generated declarations: the COM base interface, which the headers' interfaces build on.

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
