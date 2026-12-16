// test: skip_on(.WASM, reason = "links a native C library that has no wasm build")
// Cross-checks against the C implementations in stb_image (zlib decoder) and stb_image_write
// (zlib compressor): our streams decode there, theirs decode here. Native services only.
//
//     jaic stdlib/Extensions/Deflate/tests/stb.jai -interp

#load "support/helpers.jai";
#import "stb_image";
#import "stb_image_write";

// Each stb library allocates from its own C runtime, which on Windows is a static one with its own
// heap, so a buffer goes back to the library that made it: stbi_image_free for stb_image's, and for
// stb_image_write's the jai_stbiw_free that tools/native/native-libs.json adds to the library.
write_library :: #library,system "stb_image_write";
jai_stbiw_free :: (memory: *void) #foreign write_library;

stb_compress :: (data: [] u8, quality: s32) -> [] u8 {
    length: s32;
    packed := stbi_zlib_compress(data.data, cast(s32) data.count, *length, quality);

    result: [] u8;
    result.count = length;
    result.data = alloc(max(length, 1));

    for 0..length - 1 result[it] = packed[it];

    jai_stbiw_free(packed);

    return result;
}

main :: () {
    inputs: [5][] u8;
    inputs[0] = text_bytes(30000, 41);
    inputs[1] = random_bytes(5000, 42);
    inputs[2] = image_bytes(40000, 43);
    inputs[3] = run_bytes(20000);
    inputs[4] = all_byte_values();

    for data: inputs {
        label := tprint("input of % bytes", data.count);

        // stb's streams decode here.
        for quality: s32.[1, 5, 8, 9] {
            packed := stb_compress(data, quality);
            output, error := inflate(packed, .ZLIB);
            ok := error.kind == .NONE;

            check(ok, tprint("%: stb quality % stream failed: %", label, quality, error));
            check(ok && same_bytes(output, data), tprint("%: stb quality % stream differs", label, quality));

            if ok free(output.data);

            free(packed.data);
        }

        // Ours decode there. stb does not check the checksum, so compare the bytes themselves.
        for level: s32.[0, 1, 4, 6, 9] {
            packed := deflate(data, .ZLIB, .{ level = level });

            length: s32;
            output := stbi_zlib_decode_malloc(packed.data, cast(s32) packed.count, *length);

            check(output != null, tprint("%: stb rejected our level % stream", label, level));

            if output {
                check(length == data.count, tprint("%: stb read % bytes of our level % stream", label, length, level));

                same := length == data.count;

                for 0..data.count - 1 {
                    if !same break;
                    if output[it] != data[it] same = false;
                }

                check(same, tprint("%: stb output differs for our level % stream", label, level));
                stbi_image_free(output);
            }

            free(packed.data);
        }
    }

    assert(failures == 0);
    print("ok\n");
}

//= exit 0
