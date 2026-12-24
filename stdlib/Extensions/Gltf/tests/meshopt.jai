// Ours: a buffer that only stands in for EXT_meshopt_compression data has nothing to load, and the error says why.
#import "Basic";
#import "String";
#import "Extensions/Testing";
#import "Extensions/Gltf";

#scope_export

FALLBACK :: "{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"EXT_meshopt_compression\"],\"extensionsRequired\":[\"EXT_meshopt_compression\"],\"buffers\":[{\"byteLength\":4,\"uri\":\"data:application/octet-stream;base64,AAAAAA==\"},{\"byteLength\":16,\"extensions\":{\"EXT_meshopt_compression\":{\"fallback\":true}}}]}";

meshopt_fallback_buffer_is_refused_by_name :: () {
    asset, error := gltf_load(FALLBACK);

    defer gltf_free(*asset);
    defer gltf_error_free(*error);

    expect_equal(error.kind, Gltf_Error_Kind.RESOLVE);
    expect_equal(error.path, "/buffers/1");
    expect(contains(error.message, "EXT_meshopt_compression"), error.message);
} @test
