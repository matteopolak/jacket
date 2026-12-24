// Decodes the largest entry of an ICO file into owned RGBA8 pixels. Supports PNG payloads and
// DIBs with an AND mask: 1, 4 and 8-bit palettes, 16, 24 and 32-bit colour, and BI_BITFIELDS
// channel masks. Run-length compressed DIBs fail with `.UNSUPPORTED`; entry offsets are checked
// before access. When the largest entry cannot be decoded the next largest is tried, and so on
// down the file; if none decodes, the error is the largest entry's. Use [decode_ico_entry] for a
// particular entry, which never falls back.
//
// ```jai
// Icons :: #import "Ico_File";
// bytes := Icons.create_ico_file(1, 1, 4, u8.[0, 0, 255, 255].data);
// defer free(bytes);
// image, error := decode_ico(cast([] u8) bytes);
// defer free(*image);
// assert(error.kind == .NONE && image.width == 256);
// ```
decode_ico :: (data: [] u8) -> Image, Image_Error {
    image, ok, message := ico_decode(data, -1);
    if !ok return .{}, classify(message);

    return image, .{};
}

// Decodes ICO directory entry `index` (counting from 0), and only that entry. An index past the
// last entry fails with `.CORRUPT`. See [decode_ico].
//
// ```jai
// Icons :: #import "Ico_File";
// bytes := Icons.create_ico_file(1, 1, 4, u8.[0, 0, 255, 255].data);
// defer free(bytes);
// image, error := decode_ico_entry(cast([] u8) bytes, 0);
// defer free(*image);
// assert(error.kind == .NONE && image.width == 256);
//
// _, missing := decode_ico_entry(cast([] u8) bytes, 5);
// assert(missing.kind == .CORRUPT);
// ```
decode_ico_entry :: (data: [] u8, index: s64) -> Image, Image_Error {
    if index < 0 return .{}, .{ .CORRUPT, "ICO entry out of range" };

    image, ok, message := ico_decode(data, index);
    if !ok return .{}, classify(message);

    return image, .{};
}

#scope_module
ico_decode :: (data: [] u8, entry: s64) -> image: Image, ok: bool, error: string {
    if data.count < 6 return .{}, false, "truncated ICO header";
    if ico_word(data, 0) != 0 || ico_word(data, 2) != 1 return .{}, false, "not an ICO";

    count := ico_word(data, 4);
    if count == 0 || data.count < 6 + count * 16 return .{}, false, "truncated ICO directory";

    if entry >= 0 {
        if entry >= count return .{}, false, "ICO entry out of range";

        return ico_decode_entry(data, entry);
    }

    // Largest first, earlier entries first among equals; each key holds the area and the index.
    keys := NewArray(count, s64);

    defer array_free(keys);

    for i: 0..count - 1 {
        at := 6 + 16 * i;
        w := ifx data[at] == 0 then 256 else cast(s64) data[at];
        h := ifx data[at + 1] == 0 then 256 else cast(s64) data[at + 1];

        keys[i] = ((w * h) << 16) | (65535 - i);
    }

    Sort.quick_sort(keys, (a: s64, b: s64) -> s64 {
        if a < b return 1;
        if a > b return -1;

        return 0;
    });

    first_error: string;

    // Entries may name the same bytes. Those of a sound file add up to less than the file, so an entry
    // that would take the bytes read for nothing past that is left out, as is one that failed already.
    left := data.count;
    failed: Table(u64, bool);

    defer table_reset(*failed);

    for key: keys {
        index := 65535 - (key & 0xffff);
        length := ico_dword(data, 6 + index * 16 + 8);
        offset := ico_dword(data, 6 + index * 16 + 12);
        place := ((cast(u64) length) << 32) | cast(u64) offset;
        known, _ := table_find(*failed, place);

        if known || (length > left && first_error.count) continue;

        image, ok, message := ico_decode_entry(data, index);
        if ok return image, true, "";

        table_add(*failed, place, true);
        if offset <= data.count && length <= data.count - offset left -= length;

        if first_error.count == 0 first_error = message;
    }

    return .{}, false, first_error;
}

#scope_file
Sort :: #import "Sort";
#import "Hash_Table";

ico_decode_entry :: (data: [] u8, chosen: s64) -> image: Image, ok: bool, error: string {
    at := 6 + chosen * 16;
    length := ico_dword(data, at + 8);
    offset := ico_dword(data, at + 12);

    if offset > data.count || length > data.count - offset return .{}, false, "ICO payload out of range";

    payload := [] u8.{ length, data.data + offset };
    if detect_image_format(payload) == .PNG {
        png, failure := decode_image_as(payload, .RGBA8, .{ max_pixels = 256 * 256 });
        if failure.kind != .NONE return .{}, false, failure.message;

        return png, true, "";
    }

    return dib_decode(payload);
}

// One channel of a packed 16 or 32-bit pixel: where it sits and how wide it is. `bits` is 0 when
// the channel is absent.
Channel :: struct {
    shift: u32;
    bits: u32;
}

// Splits `mask` into position and width. A mask must be one run of set bits inside `size` bits.
channel_of :: (mask: u32, size: s64) -> Channel, bool {
    if mask == 0 return .{}, true;

    shift: u32;
    while (mask >> shift) & 1 == 0 shift += 1;

    run := mask >> shift;
    if (run & (run + 1)) != 0 return .{}, false;
    if size < 32 && (mask >> cast(u32) size) != 0 return .{}, false;

    bits: u32;

    while run != 0 {
        bits += 1;
        run >>= 1;
    }

    return .{ shift, bits }, true;
}

// A channel's value scaled to 0..255, rounded to the nearest.
scale_channel :: (pixel: u32, channel: Channel) -> u8 {
    top := ((cast(u64) 1) << channel.bits) - 1;
    value := cast(u64) ((pixel >> channel.shift) & cast(u32) top);

    return cast,trunc(u8) ((value * 255 + top / 2) / top);
}

dib_decode :: (payload: [] u8) -> image: Image, ok: bool, error: string {
    if payload.count < 40 return .{}, false, "unsupported ICO DIB header";

    header := ico_dword(payload, 0);
    if (header != 40 && header != 52 && header != 56 && header != 108 && header != 124) {
        return .{}, false, "unsupported ICO DIB header";
    }

    w := ico_dword(payload, 4);
    doubled := ico_dword(payload, 8);
    bits := ico_word(payload, 14);
    compression := ico_dword(payload, 16);
    colors_used := ico_dword(payload, 32);

    if w < 1 || w > 256 || doubled < 2 || doubled > 512 || doubled % 2 != 0 return .{}, false, "invalid ICO dimensions";
    if ico_word(payload, 12) != 1 return .{}, false, "unsupported ICO pixel encoding";

    palette := bits == 1 || bits == 4 || bits == 8;
    packed := bits == 16 || bits == 32;

    if !palette && !packed && bits != 24 return .{}, false, "unsupported ICO pixel encoding";
    if compression != 0 && !(compression == 3 && packed) return .{}, false, "unsupported ICO pixel encoding";

    // Channel masks: BI_BITFIELDS names them (three after a 40-byte header, four in a larger one);
    // plain 16-bit is 5-5-5 and plain 32-bit is 8-8-8 with alpha in the top byte.
    red, green, blue, alpha: Channel;
    table_at := header;

    if packed {
        masks: [4] u32;

        if compression == 3 {
            // A header of 56 bytes or more holds a fourth mask, for alpha, after the three colours'.
            masks_end := ifx header >= 56 then 56 else 52;

            if payload.count < masks_end return .{}, false, "truncated ICO DIB header";

            for i: 0..2 masks[i] = cast(u32) ico_dword(payload, 40 + 4 * i);
            if header >= 56 masks[3] = cast(u32) ico_dword(payload, 52);
            if header == 40 table_at = 52;
        } else if bits == 16 {
            masks = u32.[0x7c00, 0x03e0, 0x001f, 0];
        } else {
            masks = u32.[0x00ff0000, 0x0000ff00, 0x000000ff, 0xff000000];
        }

        ok: bool;
        red, ok = channel_of(masks[0], bits);
        if !ok return .{}, false, "invalid ICO channel mask";

        green, ok = channel_of(masks[1], bits);
        if !ok return .{}, false, "invalid ICO channel mask";

        blue, ok = channel_of(masks[2], bits);
        if !ok return .{}, false, "invalid ICO channel mask";

        alpha, ok = channel_of(masks[3], bits);
        if !ok return .{}, false, "invalid ICO channel mask";

        if red.bits == 0 || green.bits == 0 || blue.bits == 0 return .{}, false, "invalid ICO channel mask";

        if (masks[0] & masks[1]) != 0 || (masks[0] & masks[2]) != 0 || (masks[1] & masks[2]) != 0 || (masks[3] & (masks[0] | masks[1] | masks[2])) != 0 {
            return .{}, false, "invalid ICO channel mask";
        }
    }

    // Palette entries are 4 bytes each. 16 to 32-bit images may carry an unused table too.
    colors := colors_used;
    if palette && colors == 0 colors = 1 << bits;
    if colors > 256 || (palette && colors > (cast(s64) 1) << bits) return .{}, false, "invalid ICO palette size";

    h := doubled / 2;
    stride := ((w * bits + 31) / 32) * 4;
    mask_stride := ((w + 31) / 32) * 4;
    pixels_at := table_at + 4 * colors;
    mask_at := pixels_at + stride * h;

    if payload.count < mask_at + mask_stride * h return .{}, false, "truncated ICO pixels or mask";

    image := make_image(cast(s32) w, cast(s32) h, .RGBA8);

    // Straight alpha only counts when some pixel has it: a zero alpha plane is legacy 0RGB.
    any_alpha := false;

    if alpha.bits != 0 {
        for y: 0..h - 1 for x : 0..w - 1 {
            if scale_channel(packed_pixel(payload, pixels_at + y * stride, x, bits), alpha) != 0 any_alpha = true;
        }
    }

    for y: 0..h - 1 for x : 0..w - 1 {
        row := pixels_at + (h - 1 - y) * stride;
        target := (y * w + x) * 4;
        a: u8 = 255;

        if palette {
            index := palette_index(payload, row, x, bits);
            if index >= colors {
                free(*image);
                return .{}, false, "ICO palette index out of range";
            }

            entry := table_at + 4 * index;

            image.pixels[target] = payload[entry + 2];
            image.pixels[target + 1] = payload[entry + 1];
            image.pixels[target + 2] = payload[entry];
        } else if bits == 24 {
            source := row + x * 3;
            image.pixels[target] = payload[source + 2];
            image.pixels[target + 1] = payload[source + 1];
            image.pixels[target + 2] = payload[source];
        } else {
            pixel := packed_pixel(payload, row, x, bits);

            image.pixels[target] = scale_channel(pixel, red);
            image.pixels[target + 1] = scale_channel(pixel, green);
            image.pixels[target + 2] = scale_channel(pixel, blue);
            if any_alpha a = scale_channel(pixel, alpha);
        }

        if (payload[mask_at + (h - 1 - y) * mask_stride + x / 8] & (128 >> (x % 8))) != 0 a = 0;

        image.pixels[target + 3] = a;
    }

    return image, true, "";
}

palette_index :: (payload: [] u8, row: s64, x: s64, bits: s64) -> s64 {
    if bits == 8 return payload[row + x];

    byte := payload[row + x * bits / 8];
    shift := 8 - bits - (x * bits) % 8;

    return (cast(s64) byte >> shift) & ((1 << bits) - 1);
}

packed_pixel :: (payload: [] u8, row: s64, x: s64, bits: s64) -> u32 {
    if bits == 16 return cast(u32) ico_word(payload, row + x * 2);

    return cast(u32) ico_dword(payload, row + x * 4);
}

ico_word :: (data: [] u8, at: s64) -> s64 {
    return cast(s64) data[at] | ((cast(s64) data[at + 1]) << 8);
}

ico_dword :: (data: [] u8, at: s64) -> s64 {
    return ico_word(data, at) | (ico_word(data, at + 2) << 16);
}
