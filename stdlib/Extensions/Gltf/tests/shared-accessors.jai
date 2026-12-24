// Accessors that share bytes count each time against `max_buffer_bytes`.
#import "Basic";
#import "Extensions/Gltf";

main :: () {
    text := "{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":4,\"uri\":\"data:application/octet-stream;base64,AAAAAA==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":4}],\"accessors\":[{\"bufferView\":0,\"componentType\":5121,\"count\":4,\"type\":\"SCALAR\"},{\"bufferView\":0,\"componentType\":5121,\"count\":4,\"type\":\"SCALAR\"}]}";

    asset, error := gltf_load(text, .{}, .{ max_buffer_bytes = 8 });

    assert(error.kind == .NONE, "%", error.message);
    gltf_free(*asset);

    _, error = gltf_load(text, .{}, .{ max_buffer_bytes = 7 });

    assert(error.kind == .LIMIT && error.path == "/accessors/1", "% %", error.kind, error.path);
    gltf_error_free(*error);
    print("ok\n");
}

//= stdout
//| ok
