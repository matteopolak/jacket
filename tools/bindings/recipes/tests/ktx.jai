// Run by tools/bindings/recipe_tests.py for each tested version of the `ktx` recipe. It needs no GPU: the
// textures are compressed, written, read back and decoded in memory.

#import "Basic";
#import "Extensions/Bindings/Ktx";
#import "Vulkan";

SIDE :: 16;

// A diagonal gradient from green to red, which a 4x4 block can follow with two end colors.
pixels: [SIDE * SIDE * 4] u8;

check :: (error: ktx_error_code_e) {
    assert(error == .SUCCESS, "%", to_string(ktxErrorString(error)));
}

new_texture :: () -> *ktxTexture2 {
    info: ktxTextureCreateInfo;
    info.vkFormat = cast(u32) VkFormat.R8G8B8A8_UNORM;
    info.baseWidth = SIDE;
    info.baseHeight = SIDE;
    info.baseDepth = 1;
    info.numDimensions = 2;
    info.numLevels = 1;
    info.numLayers = 1;
    info.numFaces = 1;

    texture: *ktxTexture2;

    check(ktxTexture2_Create(*info, .ALLOC_STORAGE, *texture));
    check(ktxTexture_SetImageFromMemory(cast(*ktxTexture) texture, 0, 0, 0, pixels.data, pixels.count));

    return texture;
}

// Writes the texture as a KTX 2 file in memory, destroys it and reads it back.
reload :: (texture: *ktxTexture2) -> *ktxTexture2, file_size: ktx_size_t {
    bytes: *u8;
    size: ktx_size_t;

    check(ktxTexture_WriteToMemory(cast(*ktxTexture) texture, *bytes, *size));
    ktxTexture2_Destroy(texture);
    assert(memcmp(bytes, "\xABKTX 20\xBB".data, 8) == 0);

    loaded: *ktxTexture2;

    check(ktxTexture2_CreateFromMemory(bytes, size, .LOAD_IMAGE_DATA_BIT, *loaded));
    assert(loaded.baseWidth == SIDE && loaded.baseHeight == SIDE);
    crt_free(bytes);

    return loaded, size;
}

// Each channel is within `tolerance` of the source.
compare :: (texture: *ktxTexture2, tolerance: int) {
    offset: ktx_size_t;

    check(ktxTexture_GetImageOffset(cast(*ktxTexture) texture, 0, 0, 0, *offset));
    decoded := ktxTexture_GetData(cast(*ktxTexture) texture) + offset;

    for pixels {
        assert(abs(cast(int) decoded[it_index] - cast(int) it) <= tolerance,
               "byte % is %, not %", it_index, decoded[it_index], it);
    }
}

main :: () {
    for y: 0..SIDE - 1 {
        for x: 0..SIDE - 1 {
            pixel := pixels.data + (y * SIDE + x) * 4;
            pixel[0] = cast(u8) ((x + y) * 8);
            pixel[1] = cast(u8) (255 - (x + y) * 8);
            pixel[2] = 128;
            pixel[3] = 255;
        }
    }

    // Zstandard is lossless.
    deflated := new_texture();

    check(ktxTexture2_DeflateZstd(deflated, 9));
    loaded, size := reload(deflated);

    assert(size < pixels.count);
    compare(loaded, 0);
    ktxTexture2_Destroy(loaded);

    // Basis Universal's UASTC, transcoded back to pixels.
    basis := new_texture();
    params: ktxBasisParams;
    params.structSize = size_of(ktxBasisParams);
    params.uastc = true;
    params.threadCount = 1;
    check(ktxTexture2_CompressBasisEx(basis, *params));
    basis_loaded := reload(basis);

    assert(ktxTexture2_NeedsTranscoding(basis_loaded));
    check(ktxTexture2_TranscodeBasis(basis_loaded, .TTF_RGBA32, 0));
    compare(basis_loaded, 8);
    ktxTexture2_Destroy(basis_loaded);

    // ASTC, in 6x6 blocks of 16 bytes, decoded back to pixels.
    astc := new_texture();

    check(ktxTexture2_CompressAstc(astc, 98));
    astc_loaded := reload(astc);

    assert(astc_loaded.isCompressed);
    assert(astc_loaded.dataSize == 3 * 3 * 16);
    assert(astc_loaded.vkFormat == cast(u32) VkFormat.ASTC_6x6_UNORM_BLOCK);
    check(ktxTexture2_DecodeAstc(astc_loaded));
    compare(astc_loaded, 8);
    ktxTexture2_Destroy(astc_loaded);

    print("ok\n");
}

#scope_file

// The bytes `ktxTexture_WriteToMemory` returns are the C library's allocation. On Windows the library has a C
// runtime of its own, whose allocations are in the process heap.
#if OS == .WINDOWS {
    kernel32 :: #system_library "kernel32";
    GetProcessHeap :: () -> *void #c_call #foreign kernel32;
    HeapFree :: (heap: *void, flags: u32, memory: *void) -> s32 #c_call #foreign kernel32;

    crt_free :: (memory: *void) {
        assert(HeapFree(GetProcessHeap(), 0, memory) != 0);
    }
} else {
    libc :: #system_library "libc";
    crt_free :: (memory: *void) #c_call #foreign libc "free";
}

#import "Math";
