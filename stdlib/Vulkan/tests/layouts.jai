// test: only(.LINUX)
// Ours: the size of each Vulkan declaration on the CPU it is compiled for.
// The declarations are the ones of the CPU they are compiled for: a record that holds a pointer has that CPU's size.
// The sizes are checked while compiling, so a check for another CPU (`jaic -check -target ...`) checks that CPU's declarations.
#import "Basic";
#import "Vulkan";

#assert size_of(VkBaseInStructure) == 2 * size_of(*void);
#assert size_of(VkExtent2D) == 8;

main :: () {
    print("ok\n");
}

//= stdout
//| ok
