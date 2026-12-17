// Written by hand beside the generated declarations: the COM base interface, which the headers' interfaces build on.

// The COM base interface: its table is `vtable` and its slots are `#cpp_method`s. The layout is the one
// of the header's `IUnknown`.
// Sources: [@kevinw/jai-imgui, examples/imgui_impl_d3d11.jai:739]
IUnknown :: struct {
    vtable: *IUnknown_VTable;
}

// The slots of `IUnknown`'s table, in the order the layout fixes.
// Sources: [@kevinw/jai-imgui, examples/d3d11_shader.jai:563]
IUnknown_VTable :: struct {
    QueryInterface: (this: *IUnknown, riid: *IID, ppvObject: **void) -> HRESULT #cpp_method;
    AddRef: (this: *IUnknown) -> u32 #cpp_method;
    Release: (this: *IUnknown) -> u32 #cpp_method;
}

// Asks `this` for the interface `riid` names and stores it in `ppvObject`. The result is the `HRESULT` the slot returns.
// Sources: [@creikey/fastcord, src/video/capture_windows.jai:356]
IUnknown_QueryInterface :: inline (this: *IUnknown, riid: *IID, ppvObject: **void) -> HRESULT {
    return this.vtable.QueryInterface(this, riid, ppvObject);
}

// Adds a reference to `this` and returns the new count.
// Sources: [@creikey/fastcord, src/gfx/backend_d3d11_windows.jai:561]
IUnknown_AddRef :: inline (this: *IUnknown) -> u32 {
    return this.vtable.AddRef(this);
}

// Gives up a reference to `this` and returns the count left; at zero the object frees itself.
// Sources: [@creikey/fastcord, src/video/capture_windows.jai:27]
IUnknown_Release :: inline (this: *IUnknown) -> u32 {
    return this.vtable.Release(this);
}
