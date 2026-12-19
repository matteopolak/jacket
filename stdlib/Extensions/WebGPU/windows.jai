// Windows: HWND surfaces for Window_Creation's windows (wgpu-native presents through D3D12,
// Vulkan or GL), and the system libraries the static wgpu_native.lib needs when `jaic`
// links it. The library carries import stubs for most DLLs it calls; these are the rest.

#scope_module

Win32 :: #import "internal/bindings/windows-api/kernel";

// The executable's module handle, which WGPUSurfaceSourceWindowsHWND wants with the window.
webgpu_module_instance :: () -> *void {
    return Win32.GetModuleHandleW(null);
}

wgpu_d3dcompiler :: #system_library,link_always "d3dcompiler"; @native(external)
wgpu_ws2_32 :: #system_library,link_always "ws2_32"; @native(external)
wgpu_userenv :: #system_library,link_always "userenv"; @native(external)
wgpu_bcrypt :: #system_library,link_always "bcrypt"; @native(external)
wgpu_ntdll :: #system_library,link_always "ntdll"; @native(external)
wgpu_opengl32 :: #system_library,link_always "opengl32"; @native(external)
wgpu_propsys :: #system_library,link_always "propsys"; @native(external)
wgpu_runtimeobject :: #system_library,link_always "runtimeobject"; @native(external)
wgpu_user32 :: #system_library,link_always "user32"; @native(external)
wgpu_gdi32 :: #system_library,link_always "gdi32"; @native(external)
wgpu_advapi32 :: #system_library,link_always "advapi32"; @native(external)
wgpu_ole32 :: #system_library,link_always "ole32"; @native(external)
wgpu_oleaut32 :: #system_library,link_always "oleaut32"; @native(external)
