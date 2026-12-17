// test: only(.LINUX,.MACOS)
// The `static const` integers of the header, such as `VK_BUFFER_USAGE_2_*` and `VK_ACCESS_2_*`, are constants of the type the
// header declares for them, so they combine into the 64-bit flags that the structures take.
#import "Basic";
Vulkan :: #import "Vulkan"(VK_NO_PROTOTYPES = true);

main :: () {
    usage: Vulkan.VkBufferUsageFlags2 = Vulkan.VK_BUFFER_USAGE_2_TRANSFER_SRC_BIT | Vulkan.VK_BUFFER_USAGE_2_TRANSFER_DST_BIT;
    access: Vulkan.VkAccessFlags2 = Vulkan.VK_ACCESS_2_SHADER_READ_BIT | Vulkan.VK_ACCESS_2_MEMORY_WRITE_BIT;

    #assert type_of(Vulkan.VK_BUFFER_USAGE_2_TRANSFER_SRC_BIT) == Vulkan.VkBufferUsageFlagBits2;
    #assert type_of(Vulkan.VK_ACCESS_2_NONE) == Vulkan.VkAccessFlagBits2;

    assert(usage == 3);
    assert(access & Vulkan.VK_ACCESS_2_SHADER_READ_BIT != 0);
    assert(Vulkan.VK_ACCESS_2_NONE == 0);
    print("ok\n");
}

// Ours: Vulkan binding generated from the header
//= stdout
//| ok
