GLTF_BASE :: #string END
{"asset":{"version":"2.0"},"buffers":[{"byteLength":12,"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAA"}],"bufferViews":[{"buffer":0,"byteLength":12}],"accessors":[{"bufferView":0,"componentType":5126,"count":1,"type":"VEC3","min":[0,0,0],"max":[0,0,0]}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"nodes":[{"mesh":0,"children":[1],"translation":[1,2,3]},{"scale":[2,2,2]}],"scenes":[{"nodes":[0]}],"scene":0}
END;

GLTF_DAMAGE :: "{}[],:\"\\ 0123456789-";

// Loads the bytes, releases whatever came back, and says whether they were accepted.
gltf_try :: (bytes: string, options: Target.Gltf_Options) -> bool {
    asset, error := Target.gltf_load(bytes, .{}, options);

    defer Target.gltf_error_free(*error);

    if error.kind != .NONE return false;

    Target.gltf_free(*asset);

    return true;
}

gltf_small_options :: () -> Target.Gltf_Options {
    options: Target.Gltf_Options;
    options.max_size = 1 << 20;
    options.max_buffer_bytes = 1 << 20;
    options.max_count = 1000;
    options.max_depth = 16;

    return options;
}

// A base64 data URI can carry bytes the document claims; damaged documents may still load, but never crash.
fuzz_gltf_damaged :: (r: *Rng) {
    bytes: [..] u8;
    bytes.allocator = temp;
    array_add(*bytes, ..cast([] u8) GLTF_BASE);

    for 0..below(r, 4) {
        if bytes.count == 0 break;

        at := below(r, bytes.count);
        what := below(r, 5);

        if what == 0 bytes[at] ^= cast(u8) (1 << cast(u8) below(r, 8));
        else if what == 1 array_ordered_remove_by_index(*bytes, at);
        else if what == 2 array_insert_at(*bytes, GLTF_DAMAGE[below(r, GLTF_DAMAGE.count)], at);
        else if what == 3 bytes[at] = GLTF_DAMAGE[below(r, GLTF_DAMAGE.count)];
        else bytes.count = at;
    }

    gltf_try(string.{ bytes.count, bytes.data }, gltf_small_options());
}

// The undamaged base document loads, and a GLB container around it too, whatever the bytes after its chunks.
fuzz_gltf_container :: (r: *Rng) {
    assert(gltf_try(GLTF_BASE, gltf_small_options()), "the base document loads");

    json := GLTF_BASE;
    padded := (json.count + 3) / 4 * 4;
    tail := gen(r, string);

    if tail.count > 64 tail.count = 64;

    out: [..] u8;
    out.allocator = temp;

    put :: (out: *[..] u8, value: u32) {
        for 0..3 array_add(out, cast,trunc(u8) (value >> cast(u32) (8 * it)));
    }

    put(*out, 0x46546C67); // "glTF"
    put(*out, 2);
    put(*out, cast(u32) (12 + 8 + padded));
    put(*out, cast(u32) padded);
    put(*out, 0x4E4F534A); // "JSON"
    array_add(*out, ..cast([] u8) json);
    for json.count..padded - 1 array_add(*out, 0x20);

    glb := string.{ out.count, out.data };

    assert(gltf_try(glb, gltf_small_options()), "a GLB with only a JSON chunk loads");

    if chance(r, 2) && out.count > 0 {
        for 0..below(r, 3) out[below(r, out.count)] = gen(r, u8);
    } else array_add(*out, ..cast([] u8) tail);

    gltf_try(string.{ out.count, out.data }, gltf_small_options());
}

// Arbitrary bytes, as text and as a container, never crash the loader.
fuzz_gltf_arbitrary :: (r: *Rng) {
    input := gen(r, string);

    gltf_try(input, gltf_small_options());

    if input.count >= 12 {
        out: [..] u8;
        out.allocator = temp;
        array_add(*out, ..cast([] u8) "glTF\x02\x00\x00\x00");
        array_add(*out, ..cast([] u8) input);

        gltf_try(string.{ out.count, out.data }, gltf_small_options());
    }
}
