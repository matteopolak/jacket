// Bindings to the Vulkan graphics API: the core types, constants and procedures from the system's Vulkan
// library.
//
// Start from `vkCreateInstance`; `vkGetInstanceProcAddr` looks up the other procedures by name.
//
// `#import "Vulkan"()(VK_NO_PROTOTYPES = true)` leaves out the procedures, as defining `VK_NO_PROTOTYPES` does for the C
// header: the types, constants and `PFN_` procedure types stay, the program does not link the Vulkan library, and it
// loads every procedure itself, starting with `vkGetInstanceProcAddr` from a library it opens.

#module_parameters()(
    // Leaves out the procedure declarations.
    VK_NO_PROTOTYPES := false
);

#assert OS == .WINDOWS || OS == .LINUX || OS == .MACOS, "Vulkan requires its documented native platform";

#if OS == .WINDOWS {
    #load "declarations/windows.jai";

    #if !VK_NO_PROTOTYPES #load "declarations/windows-prototypes.jai";
} else {
    #load "declarations.jai";

    #if !VK_NO_PROTOTYPES #load "declarations-prototypes.jai";
}
