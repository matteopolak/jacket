// test: only(.LINUX,.MACOS)
// A `Vk*Flags` typedef is the `enum_flags` of its `Vk*FlagBits`, also with a vendor suffix, so the bits combine by name.
#import "Basic";
Vulkan :: #import "Vulkan"(VK_NO_PROTOTYPES = true);

main :: () {
    severity: Vulkan.VkDebugUtilsMessageSeverityFlagsEXT = .ERROR_BIT_EXT | .WARNING_BIT_EXT;
    queues: Vulkan.VkQueueFlags = .GRAPHICS_BIT | .COMPUTE_BIT;

    assert(severity & .ERROR_BIT_EXT != 0);
    assert(severity & .INFO_BIT_EXT == 0);
    assert(queues & .COMPUTE_BIT != 0);
    print("ok\n");
}

// Ours: Vulkan binding generated from the header
//= stdout
//| ok
