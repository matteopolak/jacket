// Bindings to the Vulkan graphics API: the core types, constants and procedures from the system's Vulkan
// library.
//
// Start from `vkCreateInstance`; `vkGetInstanceProcAddr` looks up the other procedures by name.
//
// `#import "Vulkan"(VK_NO_PROTOTYPES = true)` leaves out the procedures, as defining `VK_NO_PROTOTYPES` does for the C
// header: the types, constants and `PFN_` procedure types stay, the program does not link the Vulkan library, and it
// loads every procedure itself, starting with `vkGetInstanceProcAddr` from a library it opens.

#module_parameters(
    // Leaves out the procedure declarations.
    // Sources: [@52hells/volk-jai, module.jai:13]
    VK_NO_PROTOTYPES := false
);

#assert OS == .WINDOWS || OS == .LINUX || OS == .MACOS, "Vulkan requires its documented native platform";

// The declarations are the recipe's; `jacket dep add vulkan@<version>` changes their version.
#if VK_NO_PROTOTYPES {
    using Declarations :: #import "Extensions/Bindings/Vulkan/No_Prototypes";
} else {
    using Declarations :: #import "Extensions/Bindings/Vulkan";
}
