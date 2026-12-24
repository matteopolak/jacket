#scope_file
#import "Basic";
#import "String";
#import "Extensions/Testing";
#import "Extensions/Gltf";
Raster :: #import "Extensions/Image";
#import "Base64";

image_resolver :: (user: *void, uri: string, limit: s64) -> string, bool {
    // Exercise the loader's checks even when the callback ignores its limit.
    return copy_string((cast(*string) user).*), uri == "pixel.png";
}

check_document :: (text: string, valid: bool) {
    tally: Tally;
    accepted: bool;

    {
        push_allocator(tally_proc, *tally);
        a, e := gltf_load(text);

        accepted = e.kind == .NONE;
        gltf_free(*a);
        gltf_error_free(*e);
    }

    expect_equal(accepted, valid, text);
    expect_equal(tally.outstanding, 0);
}

// Eight signature bytes, then the length, type, 13 data bytes and checksum of IHDR.
PNG_HEADER_END :: 8 + 25;

#scope_export
image_resources_and_budgets :: () {
    image := Raster.make_image(2, 2, .RGBA8);

    defer Raster.free(*image);
    png := Raster.encode_image(image, .PNG);

    defer free(png.data);
    bytes := cast(string) png;
    encoded := base64_encode(bytes);

    defer free(encoded);
    uri := tprint("data:image/png;base64,%", encoded);
    text := tprint("{\"asset\":{\"version\":\"2.0\"},\"images\":[{\"uri\":\"%\"}]}", uri);

    check_document(text, true);

    for n: 0..bytes.count - 1 {
        part := base64_encode(slice(bytes, 0, n));

        defer free(part);
        cut := tprint("{\"asset\":{\"version\":\"2.0\"},\"images\":[{\"uri\":\"data:image/png;base64,%\"}]}", part);

        // Images are checked by header: a PNG loads once its signature and IHDR chunk are whole.
        check_document(cut, n >= PNG_HEADER_END);
    }

    corrupt := copy_string(bytes);

    defer free(corrupt);
    corrupt[PNG_HEADER_END - 1] ^= 1; // IHDR checksum
    corrupt_encoded := base64_encode(corrupt);

    defer free(corrupt_encoded);
    check_document(tprint("{\"asset\":{\"version\":\"2.0\"},\"images\":[{\"uri\":\"data:image/png;base64,%\"}]}", corrupt_encoded), false);

    mismatch := tprint("{\"asset\":{\"version\":\"2.0\"},\"images\":[{\"uri\":\"%\",\"mimeType\":\"image/jpeg\"}]}", uri);

    check_document(mismatch, false);
    embedded := tprint("{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"uri\":\"data:application/octet-stream;base64,%\",\"byteLength\":%}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":%}],\"images\":[{\"bufferView\":0,\"mimeType\":\"image/png\"}]}", encoded, bytes.count, bytes.count);

    check_document(embedded, true);
    external :: "{\"asset\":{\"version\":\"2.0\"},\"images\":[{\"uri\":\"pixel.png\"}]}";
    for source: string.[text, external, embedded] {
        for budget: s64.[bytes.count - 1, bytes.count, bytes.count + 15, bytes.count + 16] {
            tally: Tally;
            accepted: bool;

            {
                push_allocator(tally_proc, *tally);
                a, e := gltf_load(source, .{ image_resolver, *bytes }, .{ max_buffer_bytes = budget });

                accepted = e.kind == .NONE;
                gltf_free(*a);
                gltf_error_free(*e);
            }

            expect_equal(accepted, budget >= bytes.count + 16);
            expect_equal(tally.outstanding, 0);
        }
    }

    check_document(external, false);
} @test

matrix_decomposition :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"matrix\":[1,0,0,0,0,1,0,0,0,0,1,0,3,4,5,1]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"matrix\":[-1,0,0,0,0,2,0,0,0,0,3,0,0,0,0,1]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"matrix\":[0,0,0,0,0,1,0,0,0,0,0,0,0,0,0,1]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"matrix\":[1,0,0,0,1,1,0,0,0,0,1,0,0,0,0,1]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"matrix\":[1,0,0,1,0,1,0,0,0,0,1,0,0,0,0,1]}]}", false);
} @test

skin_vertex_constraints :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAEAAAAAAD8AAAA/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAEAAAAAAL8AAMA/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAEAAM3MTD7NzEw+AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAEAAAAAAD8AAAAAAAAAAAAAAAAAAAAAAAAAPwAAAAAAAAAAAAAAAA==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AgEAAAAAAD8AAAA/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAEAAAAAAD8AAAA/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}]}", false);
} @test

inverse_bind_rows :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"skins\":[{\"joints\":[0],\"inverseBindMatrices\":0}],\"accessors\":[{\"componentType\":5126,\"count\":1,\"type\":\"MAT4\",\"bufferView\":0}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":64}],\"buffers\":[{\"byteLength\":64,\"uri\":\"data:application/octet-stream;base64,AACAPwAAAAAAAAAAAACAPwAAAAAAAIA/AAAAAAAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAACAPw==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"skins\":[{\"joints\":[0],\"inverseBindMatrices\":0}],\"accessors\":[{\"componentType\":5126,\"count\":1,\"type\":\"MAT4\",\"bufferView\":0}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":64}],\"buffers\":[{\"byteLength\":64,\"uri\":\"data:application/octet-stream;base64,AACAPwAAAAAAAAAAAAAAAAAAAAAAAIA/AAAAAAAAgD8AAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAACAPw==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"skins\":[{\"joints\":[0],\"inverseBindMatrices\":0}],\"accessors\":[{\"componentType\":5126,\"count\":1,\"type\":\"MAT4\",\"bufferView\":0}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":64}],\"buffers\":[{\"byteLength\":64,\"uri\":\"data:application/octet-stream;base64,AACAPwAAAAAAAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAAAAAAAAAAAAgD8AAIA/AAAAAAAAAAAAAAAAAACAPw==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"skins\":[{\"joints\":[0],\"inverseBindMatrices\":0}],\"accessors\":[{\"componentType\":5126,\"count\":1,\"type\":\"MAT4\",\"bufferView\":0}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":64}],\"buffers\":[{\"byteLength\":64,\"uri\":\"data:application/octet-stream;base64,AACAPwAAAAAAAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAAAAQA==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"skins\":[{\"joints\":[0],\"inverseBindMatrices\":0}],\"accessors\":[{\"componentType\":5126,\"count\":1,\"type\":\"MAT4\",\"bufferView\":0}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":64}],\"buffers\":[{\"byteLength\":64,\"uri\":\"data:application/octet-stream;base64,AACAPwAAAAAAAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAACAPw==\"}]}", true);
} @test

animation_target_scope :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"accessors\":[{\"type\":\"SCALAR\",\"componentType\":5126,\"count\":1,\"min\":[0],\"max\":[0]},{\"type\":\"VEC3\",\"componentType\":5126,\"count\":1}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"scale\"}},{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"translation\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"accessors\":[{\"type\":\"SCALAR\",\"componentType\":5126,\"count\":1,\"min\":[0],\"max\":[0]},{\"type\":\"VEC3\",\"componentType\":5126,\"count\":1}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"scale\"}},{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"scale\"}}]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"accessors\":[{\"type\":\"SCALAR\",\"componentType\":5126,\"count\":1,\"min\":[0],\"max\":[0]},{\"type\":\"VEC3\",\"componentType\":5126,\"count\":1}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"path\":\"scale\"}},{\"sampler\":0,\"target\":{\"path\":\"scale\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"accessors\":[{\"type\":\"SCALAR\",\"componentType\":5126,\"count\":1,\"min\":[0],\"max\":[0]},{\"type\":\"VEC3\",\"componentType\":5126,\"count\":1}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"scale\"}},{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"translation\"}}]},{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"scale\"}},{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"translation\"}}]}]}", true);
} @test

skin_joint_hierarchy :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"children\":[1,2]},{},{}],\"skins\":[{\"joints\":[1,2],\"skeleton\":0}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"children\":[1,2]},{},{}],\"skins\":[{\"joints\":[1,2],\"skeleton\":1}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"children\":[1]},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2],\"skeleton\":1}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"children\":[1]},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2],\"skeleton\":2}]}", false);
} @test

skin_joints_are_unique :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"children\":[1]},{}],\"skins\":[{\"joints\":[0,1]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"children\":[1]},{}],\"skins\":[{\"joints\":[1,1]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"children\":[1]},{}],\"skins\":[{\"joints\":[0,1,0]}]}", false);
} @test

skin_scene_reachability :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAEAAAAAAD8AAAA/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}],\"scenes\":[{\"nodes\":[0,1]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAEAAAAAAD8AAAA/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}],\"scenes\":[{\"nodes\":[0]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5126,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":16},{\"buffer\":0,\"byteOffset\":20,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":24,\"byteLength\":16}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAEAAAAAAD8AAAA/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}],\"scenes\":[{\"nodes\":[1]}]}", true);
} @test

quantized_skin_weights :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1,\"normalized\":true},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3,\"normalized\":true}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":8,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":12,\"byteLength\":16}],\"buffers\":[{\"byteLength\":28,\"uri\":\"data:application/octet-stream;base64,AAEAAIB/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1,\"normalized\":true},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3,\"normalized\":true}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":8,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":12,\"byteLength\":16}],\"buffers\":[{\"byteLength\":28,\"uri\":\"data:application/octet-stream;base64,AAEAAH9/AAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1,\"normalized\":true},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3,\"normalized\":true}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":8,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":12,\"byteLength\":16}],\"buffers\":[{\"byteLength\":28,\"uri\":\"data:application/octet-stream;base64,AAEAAICAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==\"}]}", false);
} @test

mixed_quantized_skin_weights :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1,\"normalized\":true},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5123,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3,\"normalized\":true}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":8,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":12,\"byteLength\":8}],\"buffers\":[{\"byteLength\":20,\"uri\":\"data:application/octet-stream;base64,AAAAAIAAAAABAAAAf38AAAAAAAA=\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1,\"normalized\":true},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5123,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3,\"normalized\":true}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":8,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":12,\"byteLength\":8}],\"buffers\":[{\"byteLength\":20,\"uri\":\"data:application/octet-stream;base64,AAAAAIAAAAABAAAAfn8AAAAAAAA=\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{\"children\":[2]},{}],\"skins\":[{\"joints\":[1,2]}],\"meshes\":[{\"primitives\":[{\"mode\":0,\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":3,\"WEIGHTS_1\":4}}]}],\"accessors\":[{\"componentType\":5126,\"type\":\"VEC3\",\"count\":1,\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":0},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":1,\"normalized\":true},{\"componentType\":5121,\"type\":\"VEC4\",\"count\":1,\"bufferView\":2},{\"componentType\":5123,\"type\":\"VEC4\",\"count\":1,\"bufferView\":3,\"normalized\":true}],\"bufferViews\":[{\"buffer\":0,\"byteOffset\":0,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":4,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":8,\"byteLength\":4},{\"buffer\":0,\"byteOffset\":12,\"byteLength\":8}],\"buffers\":[{\"byteLength\":20,\"uri\":\"data:application/octet-stream;base64,AAAAAIAAAAABAAAAgH8AAAAAAAA=\"}]}", false);
} @test

animation_rotations_are_unit :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAAAAAACAPw==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":40}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5126,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1,\"interpolation\":\"LINEAR\"}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":40,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAAAAAAAAAAAAIA/zczMPc3MTD6amZk+zczMPg==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":40}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5126,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1,\"interpolation\":\"LINEAR\"}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", false);
    // A cubic spline stores an in-tangent, a value and an out-tangent for each key; only the value is a rotation.
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":104,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAAAA=\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":104}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5126,\"count\":6,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1,\"interpolation\":\"CUBICSPLINE\"}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":104,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAzczMPc3MTD6amZk+zczMPgAAAAAAAAAAAAAAAAAAAAA=\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":104}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5126,\"count\":6,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1,\"interpolation\":\"CUBICSPLINE\"}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", false);
} @test

material_texcoords_exist :: () {
    head :: "{\"asset\":{\"version\":\"2.0\"},\"textures\":[{}],\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC2\"}],\"meshes\":[{\"primitives\":[{\"material\":0,\"attributes\":{\"POSITION\":0,\"TEXCOORD_0\":1}}]}],\"materials\":[{";

    check_document(tprint("%\"normalTexture\":{\"index\":0}}]}", head), true);
    check_document(tprint("%\"normalTexture\":{\"index\":0,\"texCoord\":1}}]}", head), false);
    check_document(tprint("%\"occlusionTexture\":{\"index\":0,\"texCoord\":1}}]}", head), false);
    check_document(tprint("%\"emissiveTexture\":{\"index\":0,\"texCoord\":1}}]}", head), false);
    check_document(tprint("%\"pbrMetallicRoughness\":{\"baseColorTexture\":{\"index\":0,\"texCoord\":1}}}]}", head), false);
    check_document(tprint("%\"pbrMetallicRoughness\":{\"metallicRoughnessTexture\":{\"index\":0,\"texCoord\":1}}}]}", head), false);
} @test

// An accessor with no buffer view reads as zeros until an extension such as mesh compression fills it, so
// there are no values to check.
accessors_without_data :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1,\"TANGENT\":2},\"mode\":0}]}],\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[1,1,1],\"max\":[2,2,2]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"},{\"componentType\":5126,\"count\":3,\"type\":\"VEC4\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0,\"skin\":0},{}],\"skins\":[{\"joints\":[1],\"inverseBindMatrices\":3}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2}}]}],\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[1,1,1]},{\"componentType\":5121,\"count\":3,\"type\":\"VEC4\"},{\"componentType\":5126,\"count\":3,\"type\":\"VEC4\"},{\"componentType\":5126,\"count\":1,\"type\":\"MAT4\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"scale\"}}]}],\"accessors\":[{\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"componentType\":5126,\"count\":2,\"type\":\"VEC3\"}]}", true);
    // Joint and weight sets must still pair up, and formats are still checked.
    check_document("{\"asset\":{\"version\":\"2.0\"},\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"JOINTS_0\":1,\"WEIGHTS_0\":2,\"JOINTS_1\":1}}]}],\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[1,1,1]},{\"componentType\":5121,\"count\":3,\"type\":\"VEC4\"},{\"componentType\":5126,\"count\":3,\"type\":\"VEC4\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"meshes\":[{\"primitives\":[{\"attributes\":{\"NORMAL\":0}}]}],\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC2\"}]}", false);
} @test

// A later 2.x file still loads unless its `minVersion` asks for more than 2.0.
later_minor_versions :: () {
    check_document("{\"asset\":{\"version\":\"2.1\"}}", true);
    check_document("{\"asset\":{\"version\":\"2.10\",\"minVersion\":\"2.0\"}}", true);
    check_document("{\"asset\":{\"version\":\"2.1\",\"minVersion\":\"2.1\"}}", false);
    check_document("{\"asset\":{\"version\":\"3.0\"}}", false);
    check_document("{\"asset\":{\"version\":\"2\"}}", false);
    check_document("{\"asset\":{\"version\":\"2.\"}}", false);
    check_document("{\"asset\":{\"version\":\"2.x\"}}", false);
} @test

// The specification only advises a field of view below Pi.
wide_fields_of_view :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"cameras\":[{\"type\":\"perspective\",\"perspective\":{\"znear\":1,\"yfov\":4}}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"cameras\":[{\"type\":\"perspective\",\"perspective\":{\"znear\":1,\"yfov\":0}}]}", false);
} @test

// Rotations and morph weights may be stored as normalized integers; translations and scales may not.
quantized_animation_outputs :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":24,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAD/fwAAAAAAAP9/\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":24}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5122,\"normalized\":true,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":24,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAD//wAAAAAAAP//\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":24}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5123,\"normalized\":true,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":16,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAB/AAAAfw==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":16}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5120,\"normalized\":true,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":16,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAD/AAAA/w==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":16}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5121,\"normalized\":true,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":16,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8/QD9AP0A/QA==\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":16}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5120,\"normalized\":true,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":24,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAABAAAAAAAAAAEA\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":24}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5122,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":24,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAACAPgAAAAAAAIA+\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":24}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5122,\"normalized\":true,\"count\":2,\"type\":\"VEC4\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"rotation\"}}]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{}],\"buffers\":[{\"byteLength\":24,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":24}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5122,\"normalized\":true,\"count\":2,\"type\":\"VEC3\"}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"translation\"}}]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"mesh\":0}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":2},\"targets\":[{\"POSITION\":2}]}]}],\"buffers\":[{\"byteLength\":12,\"uri\":\"data:application/octet-stream;base64,AAAAAAAAgD8AAAAA\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":12}],\"accessors\":[{\"bufferView\":0,\"componentType\":5126,\"count\":2,\"type\":\"SCALAR\",\"min\":[0],\"max\":[1]},{\"bufferView\":0,\"byteOffset\":8,\"componentType\":5121,\"normalized\":true,\"count\":2,\"type\":\"SCALAR\"},{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]}],\"animations\":[{\"samplers\":[{\"input\":0,\"output\":1}],\"channels\":[{\"sampler\":0,\"target\":{\"node\":0,\"path\":\"weights\"}}]}]}", true);
} @test

// A morph target may move texture coordinates and colors as well as positions, normals and tangents.
morphed_coordinates_and_colors :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC2\"},{\"componentType\":5126,\"count\":3,\"type\":\"VEC2\"}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"TEXCOORD_0\":1},\"targets\":[{\"TEXCOORD_0\":2}]}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC2\"},{\"componentType\":5120,\"normalized\":true,\"count\":3,\"type\":\"VEC2\"}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"TEXCOORD_0\":1},\"targets\":[{\"TEXCOORD_0\":2}]}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC4\"},{\"componentType\":5126,\"count\":3,\"type\":\"VEC4\"}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"COLOR_0\":1},\"targets\":[{\"COLOR_0\":2}]}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"},{\"componentType\":5122,\"normalized\":true,\"count\":3,\"type\":\"VEC3\"}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"COLOR_0\":1},\"targets\":[{\"COLOR_0\":2}]}]}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC2\"},{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"TEXCOORD_0\":1},\"targets\":[{\"TEXCOORD_0\":2}]}]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC2\"},{\"componentType\":5120,\"count\":3,\"type\":\"VEC2\"}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"TEXCOORD_0\":1},\"targets\":[{\"TEXCOORD_0\":2}]}]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC4\"},{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"COLOR_0\":1},\"targets\":[{\"COLOR_0\":2}]}]}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"accessors\":[{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\",\"min\":[0,0,0],\"max\":[0,0,0]},{\"componentType\":5126,\"count\":3,\"type\":\"VEC3\"},{\"componentType\":5122,\"normalized\":true,\"count\":3,\"type\":\"VEC3\"}],\"meshes\":[{\"primitives\":[{\"attributes\":{\"POSITION\":0,\"NORMAL\":1},\"targets\":[{\"NORMAL\":2}]}]}]}", false);
} @test

// KTX2 and WebP images belong to the texture extensions that name them.
extension_image_formats :: () {
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_texture_basisu\"],\"images\":[{\"uri\":\"data:image/ktx2;base64,q0tUWCAyMLsNChoK\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"images\":[{\"uri\":\"data:image/ktx2;base64,q0tUWCAyMLsNChoK\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_texture_basisu\"],\"images\":[{\"uri\":\"data:image/ktx2;base64,eHh4eHh4eHh4eHh4\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_texture_basisu\"],\"buffers\":[{\"byteLength\":12,\"uri\":\"data:application/octet-stream;base64,q0tUWCAyMLsNChoK\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":12}],\"images\":[{\"bufferView\":0,\"mimeType\":\"image/ktx2\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":12,\"uri\":\"data:application/octet-stream;base64,q0tUWCAyMLsNChoK\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":12}],\"images\":[{\"bufferView\":0,\"mimeType\":\"image/ktx2\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"KHR_texture_basisu\"],\"buffers\":[{\"byteLength\":12,\"uri\":\"data:application/octet-stream;base64,eHh4eHh4eHh4eHh4\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":12}],\"images\":[{\"bufferView\":0,\"mimeType\":\"image/ktx2\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"EXT_texture_webp\"],\"images\":[{\"uri\":\"data:image/webp;base64,UklGRgQAAABXRUJQ\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"images\":[{\"uri\":\"data:image/webp;base64,UklGRgQAAABXRUJQ\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"EXT_texture_webp\"],\"images\":[{\"uri\":\"data:image/webp;base64,eHh4eHh4eHh4eHh4\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"EXT_texture_webp\"],\"buffers\":[{\"byteLength\":12,\"uri\":\"data:application/octet-stream;base64,UklGRgQAAABXRUJQ\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":12}],\"images\":[{\"bufferView\":0,\"mimeType\":\"image/webp\"}]}", true);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":12,\"uri\":\"data:application/octet-stream;base64,UklGRgQAAABXRUJQ\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":12}],\"images\":[{\"bufferView\":0,\"mimeType\":\"image/webp\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"EXT_texture_webp\"],\"buffers\":[{\"byteLength\":12,\"uri\":\"data:application/octet-stream;base64,eHh4eHh4eHh4eHh4\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":12}],\"images\":[{\"bufferView\":0,\"mimeType\":\"image/webp\"}]}", false);
    check_document("{\"asset\":{\"version\":\"2.0\"},\"extensionsUsed\":[\"EXT_texture_webp\"],\"images\":[{\"uri\":\"data:image/png;base64,UklGRgQAAABXRUJQ\"}]}", false);
} @test
