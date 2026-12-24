// Run by tools/bindings/recipe_tests.py for each tested version of the `webgpu` recipe.
// Makes an instance and releases it, which needs no GPU.

#import "Basic";
#import "Extensions/Bindings/WebGPU";

main :: () {
    version := wgpuGetVersion();

    print("version %.%.%.%\n", version >> 24, (version >> 16) & 0xff, (version >> 8) & 0xff, version & 0xff);

    instance := wgpuCreateInstance(null);

    assert(instance != null);

    wgpuInstanceAddRef(instance);
    wgpuInstanceRelease(instance);
    wgpuInstanceProcessEvents(instance);
    wgpuInstanceRelease(instance);

    print("ok\n");
}
