// The smallest iOS app that draws: it logs a line, clears the screen to red with Metal and keeps presenting frames
// until the system ends the app. Build it with `jacket build --target ios-simulator`, install
// `target/out/ios-simulator/debug/hello.app` with `xcrun simctl install booted`, start it with
// `xcrun simctl launch --console booted dev.jacket.hello`, and read the lines with
// `xcrun simctl spawn booted log stream --predicate 'subsystem == "jai"'`.
#import "Basic";
#import "Extensions/iOS_App"(MAIN = app_main);
#import "Metal";

app_main :: () {
    log_write(.DEFAULT, "jai", "JAI_IOS_HELLO: hello from Jai");
    print("JAI_IOS_HELLO: and through print\n");

    init_metal();

    device := cast(*MTLDevice) MTLCreateSystemDefaultDevice();
    layer := cast(*CAMetalLayer) metal_layer();

    if !device || !layer {
        log_write(.ERROR, "jai", "JAI_IOS_NO_METAL");
        return;
    }

    CAMetalLayer.setDevice(layer, device);
    queue := MTLDevice.newCommandQueue(device);

    // Draw until the system ends the app, so a screenshot finds the frame on screen.
    drew := false;

    while true {
        pool := push_autorelease_pool();

        defer pop_autorelease_pool(pool);

        drawable := CAMetalLayer.nextDrawable(layer);

        if drawable {
            pass := MTLRenderPassDescriptor.renderPassDescriptor();
            color := MTLRenderPassColorAttachmentDescriptorArray.objectAtIndexedSubscript(MTLRenderPassDescriptor.colorAttachments(pass), 0);

            MTLRenderPassAttachmentDescriptor.setTexture(color, CAMetalDrawable.texture(drawable));
            MTLRenderPassAttachmentDescriptor.setLoadAction(color, .MTLLoadActionClear);
            MTLRenderPassAttachmentDescriptor.setStoreAction(color, .MTLStoreActionStore);
            MTLRenderPassColorAttachmentDescriptor.setClearColor(color, MTLClearColorMake(1.0, 0.0, 0.0, 1.0));

            commands := MTLCommandQueue.commandBuffer(queue);
            encoder := MTLCommandBuffer.renderCommandEncoderWithDescriptor(commands, pass);

            MTLCommandEncoder.endEncoding(encoder);
            MTLCommandBuffer.presentDrawable(commands, drawable);
            MTLCommandBuffer.commit(commands);

            if !drew {
                drew = true;
                log_write(.DEFAULT, "jai", "JAI_IOS_DREW");
            }
        }

        sleep_milliseconds(16);
    }
}
