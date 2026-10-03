// Bindings to the Vulkan graphics API: the core types, constants and procedures from the system's Vulkan
// library.
//
// Start from `vkCreateInstance`; `vkGetInstanceProcAddr` looks up the other procedures by name.

#assert OS == .WINDOWS || OS == .LINUX || OS == .MACOS, "Vulkan requires its documented native platform";

#load "declarations.jai";
