// Run by tools/bindings/recipe_tests.py for each tested version of the `vulkan` recipe.
// Asks the system's loader for its version, where there is one: macOS has none of its own, and a Windows machine without a
// GPU driver need not. There only the declarations are checked.

#import "Basic";
#import "Extensions/Bindings/Vulkan";
Types :: #import "Extensions/Bindings/Vulkan/No_Prototypes";

#assert !#exists(Types.vkCreateInstance);
#assert size_of(Types.VkInstanceCreateInfo) == size_of(VkInstanceCreateInfo);
#assert size_of(VkDispatchableHandle) == size_of(*void);

VkDispatchableHandle :: VkInstance;

main :: () {
    create: Types.PFN_vkCreateInstance;

    assert(create == null);
    print("version %.%.%\n", VK_HEADER_VERSION_COMPLETE >> 22, (VK_HEADER_VERSION_COMPLETE >> 12) & 0x3ff, VK_HEADER_VERSION);

    #if OS == .LINUX {
        version: u32;
        result := vkEnumerateInstanceVersion(*version);

        assert(result == .SUCCESS && version >= VK_API_VERSION_1_0);

        missing := vkGetInstanceProcAddr(null, "vkNoSuchProcedure");

        assert(missing == null);
    }

    print("ok\n");
}
