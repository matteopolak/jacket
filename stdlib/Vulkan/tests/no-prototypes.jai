// test: only(.LINUX,.MACOS)
// VK_NO_PROTOTYPES leaves the procedures out and keeps the types, the constants and the `PFN_` procedure types, so a
// program that loads every procedure itself does not link the Vulkan library.
#import "Basic";
Vulkan :: #import "Vulkan"(VK_NO_PROTOTYPES = true);

#assert !#exists(Vulkan.vkCreateInstance), "the prototypes are left out";

main :: () {
    create: Vulkan.PFN_vkCreateInstance;

    assert(create == null);

    info: Vulkan.VkInstanceCreateInfo;
    info.sType = .INSTANCE_CREATE_INFO;
    assert(info.sType == .INSTANCE_CREATE_INFO);
    assert(Vulkan.VK_API_VERSION_1_0 == 4194304);
    print("ok\n");
}

// Ours: Vulkan binding generated from the header
//= stdout
//| ok
