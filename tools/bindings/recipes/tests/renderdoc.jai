// Run by tools/bindings/recipe_tests.py for each tested version of the `renderdoc` recipe. There is no
// library: a running RenderDoc hands the program a table of its procedures. The test stands in for it, so
// every call goes through the declared types.

#import "Basic";
#import "Extensions/Bindings/RenderDoc";

captures: u32;
capturing: bool;

start_capture :: (device: RENDERDOC_DevicePointer, window: RENDERDOC_WindowHandle) -> void #c_call {
    capturing = true;
}

end_capture :: (device: RENDERDOC_DevicePointer, window: RENDERDOC_WindowHandle) -> u32 #c_call {
    if !capturing return 0;

    capturing = false;
    captures += 1;

    return 1;
}

number_of_captures :: () -> u32 #c_call {
    return captures;
}

version :: (major: *s32, minor: *s32, patch: *s32) -> void #c_call {
    major.* = 1;
    minor.* = 7;
    patch.* = 0;
}

table: RENDERDOC_API_1_7_0;

// What `RENDERDOC_GetAPI` of a loaded RenderDoc is.
get_api :: (wanted: RENDERDOC_Version, out: **void) -> s32 #c_call {
    if cast(u32) wanted > cast(u32) RENDERDOC_Version.eRENDERDOC_API_Version_1_7_0 return 0;

    table.GetAPIVersion = version;
    table.StartFrameCapture = start_capture;
    table.EndFrameCapture = end_capture;
    table.GetNumCaptures = number_of_captures;
    out.* = *table;

    return 1;
}

main :: () {
    entry: pRENDERDOC_GetAPI = get_api;
    api: *RENDERDOC_API_1_7_0;

    assert(entry(.eRENDERDOC_API_Version_1_1_2, cast(**void) *api) == 1);
    assert(api != null);

    major, minor, patch: s32;

    api.GetAPIVersion(*major, *minor, *patch);
    assert(major == 1 && minor == 7 && patch == 0);

    // A device is the dispatch table pointer a Vulkan instance starts with.
    dispatch_table: u32;
    instance: *void = *dispatch_table;
    device := RENDERDOC_DEVICEPOINTER_FROM_VKINSTANCE(*instance);

    assert(device == instance);

    api.StartFrameCapture(device, null);
    assert(api.EndFrameCapture(device, null) == 1);
    assert(api.EndFrameCapture(device, null) == 0);
    assert(api.GetNumCaptures() == 1);

    // Two names of one member, for the old and the new API.
    assert(cast(*void) *api.Shutdown == cast(*void) *api.RemoveHooks);
    assert(size_of(RENDERDOC_API_1_7_0) % size_of(*void) == 0);

    print("ok\n");
}
