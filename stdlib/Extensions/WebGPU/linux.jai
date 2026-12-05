// Linux: Xlib surfaces for Window_Creation's windows (wgpu-native presents through Vulkan, or
// GLES through EGL), and what the static libwgpu_native.a needs when `jaic` links it.

#scope_module

X11 :: #import "X11";
Link :: #import "internal/window/x11-link";

// The display Window_Creation opened its windows on.
webgpu_x11_display :: () -> *void {
    if !Link.session.display log_error("WebGPU: no X display (create the window first)");
    return Link.session.display;
}

wgpu_libm :: #system_library,link_always "libm"; @native(external)
wgpu_libdl :: #system_library,link_always "libdl"; @native(external)
wgpu_libpthread :: #system_library,link_always "libpthread"; @native(external)
wgpu_libgcc_s :: #system_library,link_always "libgcc_s"; @native(external)
