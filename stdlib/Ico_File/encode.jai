// How many bytes one square icon image takes in an ICO file: the pixels with their header, the
// transparency mask, and the total. `comp` is bytes per pixel (3 or 4).
// Sources: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:44:18]
get_bytes_for_image :: (comp: s32, size: s32) -> (image_bytes: s32, mask_bytes: s32, total_bytes: s32) {
    image_bytes: s32 = 2 * size * size * comp + 40;
    mask_bytes: s32 = (2 * size * size) / 8;
    return image_bytes, mask_bytes, image_bytes + 2 * mask_bytes;
}

// The total of `get_bytes_for_image` for an image of `size` by `size` pixels.
//
// ```jai
// assert(get_total_bytes_for_size(4, 16) == 2216);
// ```
// Sources: [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 1:44:18]
get_total_bytes_for_size :: (comp: s32, size: s32) -> s32 {
    _image_bytes, _mask_bytes, total_bytes := get_bytes_for_image(comp, size);
    return total_bytes;
}

// Builds an ICO file from a picture of `x` by `y` pixels, scaled to 256, 128, 48, 32 and 16 pixels
// square. `image_data` is tightly packed BGR (`comp` 3) or BGRA (`comp` 4). Returns the file's
// bytes (free them), or an empty string after logging an error.
//
// ```jai
// pixels: [16] u8;
// ico := create_ico_file(2, 2, 4, pixels.data);
// defer free(ico);
// assert(ico.count > 0);
// ```
// Sources: [@jblow-stream-2019-01-29-happy-fun-compiler-bug-time, 3:53:29], [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 0:43:24], [@jblow-2018-02-05-compiler-debugging-february-3, 3:51:41]
create_ico_file :: (x: s32, y: s32, comp: s32, image_data: *u8) -> string {
    if x <= 0 || y <= 0 || (comp != 3 && comp != 4) || !image_data {
        B.log_error("ICO requires readable tightly packed BGR/BGRA pixels with positive dimensions");
        return "";
    }

    if x > 0x7fffffff / comp {
        B.log_error("ICO source row is too wide");
        return "";
    }

    sizes: [5] s32 = .[256, 128, 48, 32, 16];
    total: s64 = 86;

    for size: sizes total += get_total_bytes_for_size(comp, size);

    result := B.alloc_string(total);
    if !result.data return "";

    memset(result.data, 0, result.count);
    Wire_Integers.store_u16(result.data, 2, 1);
    Wire_Integers.store_u16(result.data, 4, 5);
    cursor: s64 = 86;

    for size, index: sizes {
        length := get_total_bytes_for_size(comp, size);
        entry := 6 + 16 * index;
        result.data[entry] = cast,trunc(u8) size;
        result.data[entry + 1] = cast,trunc(u8) size;
        Wire_Integers.store_u16(result.data, entry + 4, 1);
        Wire_Integers.store_u16(result.data, entry + 6, cast(u16) (comp * 8));
        Wire_Integers.store_u32(result.data, entry + 8, cast(u32) length);
        Wire_Integers.store_u32(result.data, entry + 12, cast(u32) cursor);
        Wire_Integers.store_u32(result.data, cursor, 40);
        Wire_Integers.store_u32(result.data, cursor + 4, cast(u32) size);
        Wire_Integers.store_u32(result.data, cursor + 8, cast(u32) (2 * size));
        Wire_Integers.store_u16(result.data, cursor + 12, 1);
        Wire_Integers.store_u16(result.data, cursor + 14, cast(u16) (comp * 8));
        // Each resize starts from the caller's original pixels, never another frame.
        resized := Resize.resize_square(image_data, x, y, comp, result.data + cursor + 40, size);
        if !resized {
            B.free(result);
            B.log_error("ICO image resizing failed");
            return "";
        }

        if comp == 4 {
            mask := result.data + cursor + 40 + size * size * 4;
            stride := ((size + 31) / 32) * 4;

            for row: 0..size - 1 for column : 0..size - 1 {
                alpha := result.data[cursor + 40 + (row * size + column) * 4 + 3];
                if alpha == 0 mask[row * stride + column / 8] |= cast(u8) (128 >> (column % 8));
            }
        }

        cursor += length;
    }

    return result;
}

#scope_file
B :: #import "Basic";
Wire_Integers :: #import "internal/resource-wire/integers";
Resize :: #import "internal/resource-wire/ico-resize";
