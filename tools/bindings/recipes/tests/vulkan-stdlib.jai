// The standard library's `Vulkan` is the version the project adds, not the default one.

#import "Basic";
#import "Vulkan";

Library :: #import "Extensions/Bindings/Vulkan";

main :: () {
    #assert VK_HEADER_VERSION == Library.VK_HEADER_VERSION;
    #assert type_of(vkCreateInstance) == type_of(Library.vkCreateInstance);

    print("ok\n");
}

// Ours: checks our own recipes
