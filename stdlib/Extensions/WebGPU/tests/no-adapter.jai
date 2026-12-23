// test: only(.LINUX, .X64, .ARM64, reason = "asks a Linux machine for a Direct3D adapter, which none has; wgpu-native is built for x64 and ARM64")

// With no adapter to give, the request says what to install.

#import "Basic";
#import "String";
#import "Extensions/WebGPU";

logged: String_Builder;

main :: () {
    instance := wgpuCreateInstance(null);

    defer wgpuInstanceRelease(instance);

    options: WGPURequestAdapterOptions;
    options.backendType = .D3D12;

    adapter: WGPUAdapter;

    {
        new_context := context;
        new_context.logger = (message: string, data: *void, info: Log_Info) {
            append(*logged, message);
        };

        push_context new_context {
            adapter = webgpu_request_adapter(instance, *options);
        }
    }

    assert(!adapter);

    text := builder_to_string(*logged);

    assert(contains(text, "WebGPU: no adapter"), "%", text);
    assert(contains(text, "mesa-vulkan-drivers"), "%", text);
}

//= exit 0
