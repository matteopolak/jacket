// Run by tools/bindings/recipe_tests.py for each tested version of the `vma` recipe. A virtual block
// allocates from a range of numbers, so it needs no Vulkan device.

#import "Basic";
#import "Extensions/Bindings/VMA";

main :: () {
    info: VmaVirtualBlockCreateInfo;
    info.size = 1024;

    block: VmaVirtualBlock;

    assert(vmaCreateVirtualBlock(*info, *block) == .VK_SUCCESS);
    defer vmaDestroyVirtualBlock(block);

    request: VmaVirtualAllocationCreateInfo;
    request.size = 256;

    allocation: VmaVirtualAllocation;
    offset: u64;

    assert(vmaVirtualAllocate(block, *request, *allocation, *offset) == .VK_SUCCESS);
    assert(vmaIsVirtualBlockEmpty(block) == 0);
    vmaVirtualFree(block, allocation);
    assert(vmaIsVirtualBlockEmpty(block) != 0);

    print("ok\n");
}
