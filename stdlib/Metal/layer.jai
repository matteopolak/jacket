#scope_file
#import "Objective_C";

Getter :: #type (layer: *CAMetalLayer, op: Selector) -> *void #c_call;
Setter :: #type (layer: *CAMetalLayer, op: Selector, value: *void) #c_call;

#scope_export

// How a layer's extended range content maps to the brightness of the screen. `CAMetalLayer` takes one with
// `setEDRMetadata`.
// Sources: [@spec-apple-quartzcore, CAEDRMetadata]
CAEDRMetadata :: struct {
    using #as super: NSObject;
}

// Whether the layer shows its content together with the changes of the Core Animation transaction it is drawn in.
// Sources: [@spec-apple-quartzcore, CAMetalLayer.presentsWithTransaction]
presentsWithTransaction :: (layer: *CAMetalLayer) -> BOOL {
    Send :: #type (layer: *CAMetalLayer, op: Selector) -> BOOL #c_call;
    return (cast(Send) objc_msgSend)(layer, selector("presentsWithTransaction"));
}

// Shows the layer's content together with the changes of the Core Animation transaction it is drawn in, so a window
// that is being resized and what is drawn in it change at once. Then commit the command buffer, wait until it is
// scheduled and present the drawable yourself, instead of with `presentDrawable`.
//
// ```jai,only(macos) no_run
// #import "Objective_C";
//
// layer := CAMetalLayer.layer();
// setPresentsWithTransaction(layer, YES);
// ```
// Sources: [@spec-apple-quartzcore, CAMetalLayer.presentsWithTransaction]
setPresentsWithTransaction :: (layer: *CAMetalLayer, value: BOOL) {
    Send :: #type (layer: *CAMetalLayer, op: Selector, value: BOOL) #c_call;
    (cast(Send) objc_msgSend)(layer, selector("setPresentsWithTransaction:"), value);
}

// The GPU the system recommends for the layer, or null when it recommends none.
// Sources: [@spec-apple-quartzcore, CAMetalLayer.preferredDevice]
preferredDevice :: (layer: *CAMetalLayer) -> *MTLDevice {
    return cast(*MTLDevice) (cast(Getter) objc_msgSend)(layer, selector("preferredDevice"));
}

// The metadata set with `setEDRMetadata`, or null.
// Sources: [@spec-apple-quartzcore, CAMetalLayer.edrMetadata]
EDRMetadata :: (layer: *CAMetalLayer) -> *CAEDRMetadata {
    return cast(*CAEDRMetadata) (cast(Getter) objc_msgSend)(layer, selector("EDRMetadata"));
}

// Says how the layer's extended range content maps to the brightness of the screen; null removes it.
// Sources: [@spec-apple-quartzcore, CAMetalLayer.edrMetadata]
setEDRMetadata :: (layer: *CAMetalLayer, metadata: *CAEDRMetadata) {
    (cast(Setter) objc_msgSend)(layer, selector("setEDRMetadata:"), metadata);
}

// The settings of the performance display Metal draws over the layer, or null.
// Sources: [@spec-apple-quartzcore, CAMetalLayer.developerHUDProperties]
developerHUDProperties :: (layer: *CAMetalLayer) -> *NSDictionary(NSString, NSObject) {
    return cast(*NSDictionary(NSString, NSObject)) (cast(Getter) objc_msgSend)(layer, selector("developerHUDProperties"));
}

// Changes the settings of the performance display Metal draws over the layer.
// Sources: [@spec-apple-quartzcore, CAMetalLayer.developerHUDProperties]
setDeveloperHUDProperties :: (layer: *CAMetalLayer, properties: *NSDictionary(NSString, NSObject)) {
    (cast(Setter) objc_msgSend)(layer, selector("setDeveloperHUDProperties:"), properties);
}
