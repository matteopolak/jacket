// Run by tools/bindings/recipe_tests.py for each tested version of the `metal` recipe. It needs no GPU.

#import "Basic";
#import "Objective_C";
#import "Extensions/Bindings/Metal";

main :: () {
    init_objective_c();

    pool := objc_new(NSAutoreleasePool);

    defer NSAutoreleasePool.drain(pool);

    descriptor := MTLTextureDescriptor.texture2DDescriptorWithPixelFormat_width_height_mipmapped(.MTLPixelFormatRGBA8Unorm, 64, 32, NO);

    assert(descriptor != null);
    assert(MTLTextureDescriptor.width(descriptor) == 64);
    assert(MTLTextureDescriptor.height(descriptor) == 32);
    assert(MTLTextureDescriptor.pixelFormat(descriptor) == .MTLPixelFormatRGBA8Unorm);

    MTLTextureDescriptor.setWidth(descriptor, 17);
    assert(MTLTextureDescriptor.width(descriptor) == 17);

    // A record returned by value.
    pass := MTLRenderPassDescriptor.renderPassDescriptor();
    color := MTLRenderPassColorAttachmentDescriptorArray.objectAtIndexedSubscript(MTLRenderPassDescriptor.colorAttachments(pass), 0);

    MTLRenderPassColorAttachmentDescriptor.setClearColor(color, .{ 0.25, 0.5, 0.75, 1 });

    clear := MTLRenderPassColorAttachmentDescriptor.clearColor(color);

    assert(clear.red == 0.25 && clear.green == 0.5 && clear.blue == 0.75 && clear.alpha == 1);

    print("ok\n");
}
