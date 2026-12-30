// Run by tools/bindings/recipe_tests.py for each tested version of the `basis-universal` recipe. It needs no
// GPU: a picture is compressed to a KTX 2 file in memory and transcoded back to pixels.

#import "Basic";
#import "Extensions/Bindings/BasisUniversal";

SIDE :: 16;

main :: () {
    version := bu_get_version();

    print("version %.%\n", version / 100, version % 100);
    assert(bt_get_version() == version);
    bu_init();

    // Since 3.0 the caller says whether the transcoder may use SIMD code, which the recipe builds without.
    #if #exists(BT_CAP_SIMD) {
        bt_init(0);
    } else {
        bt_init();
    }

    // A diagonal gradient from green to red, which a 4x4 block can follow with two end colors.
    pixels: [SIDE * SIDE * 4] u8;

    for y: 0..SIDE - 1 {
        for x: 0..SIDE - 1 {
            pixel := pixels.data + (y * SIDE + x) * 4;
            pixel[0] = cast(u8) ((x + y) * 8);
            pixel[1] = cast(u8) (255 - (x + y) * 8);
            pixel[2] = 128;
            pixel[3] = 255;
        }
    }

    // The library's addresses are `u64`, and what it reads is in memory it allocates.
    image := bu_alloc(pixels.count);

    memcpy(cast(*u8) image, pixels.data, pixels.count);

    params := bu_new_comp_params();

    assert(bu_comp_params_set_image_rgba32(params, 0, image, SIDE, SIDE, SIDE * 4) != 0);
    assert(bu_compress_texture(params, BTF_UASTC_LDR_4X4, BU_QUALITY_MAX, BU_EFFORT_DEFAULT,
                               BU_COMP_FLAGS_KTX2_OUTPUT, 0) != 0);

    size := bu_comp_params_get_comp_data_size(params);

    assert(size > 80);

    file := bt_alloc(size);

    memcpy(cast(*u8) file, cast(*u8) bu_comp_params_get_comp_data_ofs(params), cast(s64) size);
    assert(memcmp(cast(*u8) file, "\xABKTX 20\xBB".data, 8) == 0);
    assert(bu_delete_comp_params(params) != 0);
    bu_free(image);

    texture := bt_ktx2_open(file, cast(u32) size);

    assert(texture != 0);
    assert(bt_ktx2_get_width(texture) == SIDE && bt_ktx2_get_height(texture) == SIDE);
    assert(bt_ktx2_is_uastc_ldr_4x4(texture) != 0);
    assert(bt_ktx2_start_transcoding(texture) != 0);

    decoded := bt_alloc(pixels.count);

    assert(bt_ktx2_transcode_image_level(texture, 0, 0, 0, decoded, SIDE * SIDE, TF_RGBA32, 0, 0, 0, -1, -1, 0) != 0);

    result := cast(*u8) decoded;

    for pixels {
        assert(abs(cast(int) result[it_index] - cast(int) it) <= 8, "byte % is %, not %", it_index, result[it_index], it);
    }

    bt_ktx2_close(texture);
    bt_free(decoded);
    bt_free(file);
    print("ok\n");
}

#import "Math";
