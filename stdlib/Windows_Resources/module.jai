// Windows executable resources and toolchain discovery: set an icon, embed an application manifest,
// build a GUI program without a console, and find the Windows SDK and the Visual C++ tools.
//
// The module exports nothing on other platforms. It is for build scripts: [set_icon_by_filename],
// [add_manifest_to_executable] and [disable_runtime_console] change the executable or the build,
// and [find_windows_kit_root] and [find_visual_studio_in_a_ridiculous_garbage_way] read a developer prompt's
// variables, the Visual Studio install records and the registry.

#if OS == .WINDOWS {
    #load "api.jai";
    #load "manifest.jai";
    #load "discovery.jai";
    #load "records.jai";
    #load "setup-discovery.jai";
    #load "transactions.jai";
}

#scope_module
#if OS == .WINDOWS {
    B :: #import "Basic";
    Windows_Api :: #import "internal/bindings/windows-api/kernel";
    Windows_Api_Com :: #import "internal/bindings/windows-api/com";
    Paths :: #import "internal/files/windows-text";
    Icon_Directory :: #import "internal/resource-wire/icon-directory";
}
