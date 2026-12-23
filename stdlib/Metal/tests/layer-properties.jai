// test: only(.MACOS)
// The properties of a layer that metal-cpp leaves out reach the layer.
#import "Basic";
#import "Objective_C";
#import "Metal";

main :: () {
    init_metal();
    pool := objc_new(NSAutoreleasePool);

    defer NSAutoreleasePool.drain(pool);
    layer := CAMetalLayer.layer();

    assert(layer != null);
    assert(presentsWithTransaction(layer) == NO);
    setPresentsWithTransaction(layer, YES);
    assert(presentsWithTransaction(layer) == YES);
    setPresentsWithTransaction(layer, NO);
    assert(presentsWithTransaction(layer) == NO);

    setEDRMetadata(layer, null);
    assert(EDRMetadata(layer) == null);

    Dictionary_With :: #type (class: Class, op: Selector, value: *NSString, key: *NSString) -> *NSDictionary(NSString, NSObject) #c_call;
    settings := (cast(Dictionary_With) objc_msgSend)(objc_getClass("NSDictionary"), selector("dictionaryWithObject:forKey:"), NSString.getTempString("default"), NSString.getTempString("mode"));

    setDeveloperHUDProperties(layer, settings);
    assert(developerHUDProperties(layer) != null);

    // A machine without a GPU has no device to recommend, so only the call is checked.
    preferredDevice(layer);
}

// Ours: the CAMetalLayer properties missing from metal-cpp
//= exit 0
