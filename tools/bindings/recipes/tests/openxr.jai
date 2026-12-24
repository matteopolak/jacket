// Run by tools/bindings/recipe_tests.py for each tested version of the `openxr` recipe. It needs no headset
// and no runtime: the loader reads a layer's manifest and answers for itself.

#import "Basic";
#import "File";
#import "Extensions/Bindings/OpenXR";

// An elevated process, which a CI runner is, has the loader ignore `XR_API_LAYER_PATH` on Windows.
#if OS != .WINDOWS {
    libc :: #library,system "c";
    setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #c_call #foreign libc;

    MANIFEST :: #string END
{"file_format_version": "1.0.0", "api_layer": {"name": "XR_APILAYER_jacket_test", "library_path": "layer.so",
 "api_version": "1.1", "implementation_version": "7", "description": "read by the loader"}}
END

    read_layer_manifest :: () {
        make_directory_if_it_does_not_exist("xr-layers");
        assert(write_entire_file("xr-layers/jacket_test.json", MANIFEST));
        setenv("XR_API_LAYER_PATH", "xr-layers", 1);

        count: u32;

        assert(xrEnumerateApiLayerProperties(0, *count, null) == .XR_SUCCESS);
        assert(count == 1);

        layer: XrApiLayerProperties;
        layer.type = .XR_TYPE_API_LAYER_PROPERTIES;

        assert(xrEnumerateApiLayerProperties(1, *count, *layer) == .XR_SUCCESS);
        assert(to_string(layer.layerName.data) == "XR_APILAYER_jacket_test");
        assert(to_string(layer.description.data) == "read by the loader");
        assert(layer.layerVersion == 7);
        assert(XR_VERSION_MAJOR(layer.specVersion) == 1 && XR_VERSION_MINOR(layer.specVersion) == 1);
    }
}

main :: () {
    version: XrVersion = XR_CURRENT_API_VERSION;

    print("version %.%.%\n", XR_VERSION_MAJOR(version), XR_VERSION_MINOR(version), XR_VERSION_PATCH(version));
    assert(XR_MAKE_VERSION(1, 1, 65) == XR_CURRENT_API_VERSION || XR_VERSION_PATCH(version) != 65);

    count: u32;

    assert(XR_SUCCEEDED(xrEnumerateApiLayerProperties(0, *count, null)));

    // Without a runtime there is no instance; a machine that has one gives it.
    info: XrInstanceCreateInfo;
    info.type = .XR_TYPE_INSTANCE_CREATE_INFO;
    info.applicationInfo.apiVersion = XR_CURRENT_API_VERSION;

    name := "jacket";

    memcpy(info.applicationInfo.applicationName.data, name.data, name.count);

    instance: XrInstance;
    result := xrCreateInstance(*info, *instance);

    if XR_SUCCEEDED(result) {
        xrDestroyInstance(instance);
    } else {
        assert(result == .XR_ERROR_RUNTIME_UNAVAILABLE, "%", result);
    }

    // The binding of a Vulkan session is the `Vulkan` module's handles.
    binding: XrGraphicsBindingVulkanKHR;
    device: VkDevice;

    binding.device = device;

    #if OS != .WINDOWS read_layer_manifest();

    print("ok\n");
}

#import "Vulkan";
