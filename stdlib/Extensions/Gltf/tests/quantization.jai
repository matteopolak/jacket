// Ours: KHR_mesh_quantization, which lets vertex attributes and morph targets be stored as bytes and shorts.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Gltf";

#scope_export

VALID :: "{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_mesh_quantization\"],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2},\"targets\":[{\"POSITION\":3}]}]}],\"buffers\":[{\"byteLength\":72,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAAABkAAAAAAAAAAAAZAAAAAAAAAB/AH8AAABJSUkAAAAAAMgAAAAAyAAAAAAAAAEAAAAAAAAAAgAAAAAAAAADAAAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":24,\"byteStride\":8,\"target\":34962},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":36,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":48,\"byteLength\":24,\"byteStride\":8,\"target\":34962}],\"accessors\":[{\"bufferView\":0,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[100,100,0]},{\"bufferView\":1,\"componentType\":5120,\"count\":3,\"type\":\"VEC3\",\"normalized\":true},{\"bufferView\":2,\"componentType\":5121,\"count\":3,\"type\":\"VEC2\"},{\"bufferView\":3,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,1],\"max\":[0,0,3]}],\"extensionsRequired\":[\"KHR_mesh_quantization\"]}";

NOT_REQUIRED :: "{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_mesh_quantization\"],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2},\"targets\":[{\"POSITION\":3}]}]}],\"buffers\":[{\"byteLength\":72,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAAABkAAAAAAAAAAAAZAAAAAAAAAB/AH8AAABJSUkAAAAAAMgAAAAAyAAAAAAAAAEAAAAAAAAAAgAAAAAAAAADAAAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":24,\"byteStride\":8,\"target\":34962},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":36,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":48,\"byteLength\":24,\"byteStride\":8,\"target\":34962}],\"accessors\":[{\"bufferView\":0,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[100,100,0]},{\"bufferView\":1,\"componentType\":5120,\"count\":3,\"type\":\"VEC3\",\"normalized\":true},{\"bufferView\":2,\"componentType\":5121,\"count\":3,\"type\":\"VEC2\"},{\"bufferView\":3,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,1],\"max\":[0,0,3]}]}";

SHORT_NORMAL :: "{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_mesh_quantization\"],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2},\"targets\":[{\"POSITION\":3}]}]}],\"buffers\":[{\"byteLength\":72,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAAABkAAAAAAAAAAAAZAAAAAAAAAB/AH8AAAA8PDwAAAAAAMgAAAAAyAAAAAAAAAEAAAAAAAAAAgAAAAAAAAADAAAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":24,\"byteStride\":8,\"target\":34962},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":36,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":48,\"byteLength\":24,\"byteStride\":8,\"target\":34962}],\"accessors\":[{\"bufferView\":0,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[100,100,0]},{\"bufferView\":1,\"componentType\":5120,\"count\":3,\"type\":\"VEC3\",\"normalized\":true},{\"bufferView\":2,\"componentType\":5121,\"count\":3,\"type\":\"VEC2\"},{\"bufferView\":3,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,1],\"max\":[0,0,3]}],\"extensionsRequired\":[\"KHR_mesh_quantization\"]}";

UNNORMALIZED_NORMAL :: "{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_mesh_quantization\"],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2},\"targets\":[{\"POSITION\":3}]}]}],\"buffers\":[{\"byteLength\":72,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAAABkAAAAAAAAAAAAZAAAAAAAAAB/AH8AAABJSUkAAAAAAMgAAAAAyAAAAAAAAAEAAAAAAAAAAgAAAAAAAAADAAAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":24,\"byteStride\":8,\"target\":34962},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":36,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":48,\"byteLength\":24,\"byteStride\":8,\"target\":34962}],\"accessors\":[{\"bufferView\":0,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[100,100,0]},{\"bufferView\":1,\"componentType\":5120,\"count\":3,\"type\":\"VEC3\"},{\"bufferView\":2,\"componentType\":5121,\"count\":3,\"type\":\"VEC2\"},{\"bufferView\":3,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,1],\"max\":[0,0,3]}],\"extensionsRequired\":[\"KHR_mesh_quantization\"]}";

MISALIGNED_MORPH :: "{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_mesh_quantization\"],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TEXCOORD_0\":2},\"targets\":[{\"POSITION\":3}]}]}],\"buffers\":[{\"byteLength\":72,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAAABkAAAAAAAAAAAAZAAAAAAAAAB/AH8AAABJSUkAAAAAAMgAAAAAyAAAAAAAAAEAAAAAAAAAAgAAAAAAAAADAAAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":24,\"byteStride\":8,\"target\":34962},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":36,\"byteLength\":12,\"byteStride\":4,\"target\":34962},{\"buffer\":0,\"byteOffset\":48,\"byteLength\":24,\"target\":34962}],\"accessors\":[{\"bufferView\":0,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[100,100,0]},{\"bufferView\":1,\"componentType\":5120,\"count\":3,\"type\":\"VEC3\",\"normalized\":true},{\"bufferView\":2,\"componentType\":5121,\"count\":3,\"type\":\"VEC2\"},{\"bufferView\":3,\"componentType\":5122,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,1],\"max\":[0,0,3]}],\"extensionsRequired\":[\"KHR_mesh_quantization\"]}";

loads :: (text: string) -> bool {
    asset, error := gltf_load(text);
    accepted := error.kind == .NONE;

    gltf_free(*asset);
    gltf_error_free(*error);

    return accepted;
}

quantized_attributes_load_when_the_extension_is_required :: () {
    expect(loads(VALID));

    asset, error := gltf_load(VALID);

    defer gltf_free(*asset);
    defer gltf_error_free(*error);

    positions, position_error := gltf_unpack_floats(*asset, 0);

    defer array_free(positions);
    defer gltf_error_free(*position_error);

    expect(position_error.kind == .NONE && positions.count == 9 && positions[3] == 100);
} @test

quantized_attributes_are_refused_otherwise :: () {
    expect(!loads(NOT_REQUIRED));
    expect(!loads(SHORT_NORMAL));
    expect(!loads(UNNORMALIZED_NORMAL));
    expect(!loads(MISALIGNED_MORPH));
} @test
