// JPEG decoder: baseline, extended sequential and progressive Huffman-coded images with 8-bit
// samples. Written from ITU-T T.81 and the JFIF and Adobe APP14 conventions.
//
// decode_jpeg parses the marker segments, decodes every scan into per-component sample planes
// (jpeg_scan.jai, jpeg_huffman.jai), then upsamples and colour-converts row by row
// (jpeg_output.jai). Arithmetic coding, 12-bit samples, lossless and hierarchical streams are
// refused.
//
// Damaged input never reads or writes out of bounds and always terminates. A stream that ends in
// the middle of the entropy-coded data still decodes: blocks that were not reached keep a flat
// mid-grey, and a restart interval whose data is cut short is skipped. Headers that are cut off,
// or a file without a single scan, are errors.

#load "jpeg_huffman.jai";
#load "jpeg_scan.jai";
#load "jpeg_output.jai";

#scope_module

// Decodes a baseline, extended sequential or progressive JPEG with 8-bit samples. Grayscale, YCbCr,
// RGB, CMYK and YCCK images work. Arithmetic coding and 12-bit samples are refused. Damaged data never
// reads out of bounds; a file cut off inside the pixel data still decodes, with the missing blocks grey.
//
// ```jai,no_run
// #import "File";
//
// file, found := read_entire_file("photo.jpg");
// image, failure_ok := decode_image(cast([] u8) file, .{ max_pixels = DEFAULT_MAX_PIXELS });
// ok := failure_ok.kind == .NONE;
// error := error_text(failure_ok);
// ```
decode_jpeg :: (data: [] u8, max_pixels: s64) -> image: Image, ok: bool, error: string {
    if data.count < 4 || data[0] != 0xFF || data[1] != 0xD8 return .{}, false, "not a JPEG image";

    d: *Jpeg_Decoder = alloc(size_of(Jpeg_Decoder));

    memset(d, 0, size_of(Jpeg_Decoder));
    defer jpeg_release(d);

    d.data = data.data;
    d.end = data.count;
    d.pos = 2;
    d.adobe_transform = -1;
    d.dnl_at = -1;

    error := jpeg_read_segments(d, max_pixels);
    if error.count return .{}, false, error;

    image := make_image(d.width, d.height, ifx d.ncomp == 1 then Pixel_Format.GRAY8 else Pixel_Format.RGB8);

    jpeg_write_pixels(d, image.pixels.data);

    return image, true, "";
}

#scope_module
JPEG_MAX_COMPONENTS :: 4;

// One colour component of the frame: its sampling factors, tables and decoded sample plane.
Jpeg_Component :: struct {
    id: s32;
    h: s32;
    v: s32;
    quant_id: s32;
    // Size in samples, and in blocks for a scan that holds this component alone.
    width: s32;
    height: s32;
    blocks_w: s32;
    blocks_h: s32;
    // Blocks allocated per row and per column, rounded up to whole MCUs.
    alloc_w: s32;
    alloc_h: s32;
    stride: s64;
    plane: *u8;
    coefs: *s16;
    pred: s32;
    quant_taken: bool;
    quant: [64] s32; // dequantizers in zigzag order
    quant_natural: [64] s32;
    bit_levels: [64] s8; // last transmitted progressive level, or -1 before the first scan
}

// The state of one [decode_jpeg] call: the input position, the tables, the components and the
// entropy decoder's bit buffer. Released with [jpeg_release].
Jpeg_Decoder :: struct {
    data: *u8;
    end: s64;
    pos: s64;

    // Entropy-coded segment reader.
    bits: u64;
    nbits: s64;
    pad: s64;
    marker: u8;
    eobrun: s32;

    width: s32;
    height: s32;
    ncomp: s32;
    hmax: s32;
    vmax: s32;
    mcus_x: s32;
    mcus_y: s32;
    progressive: bool;
    frame_seen: bool;
    scans: s32;
    restart_interval: s32;
    adobe_transform: s32;
    adobe_seen: bool;
    jfif_seen: bool;
    dnl_at: s64;
    dnl_seen: bool;

    comps: [4] Jpeg_Component;
    quant_defined: [4] bool;
    quant_tables: [4][64] s32;
    dc_tables: [4] Jpeg_Huffman;
    ac_tables: [4] Jpeg_Huffman;

    block: [64] s32;
}

// Frees the component planes and coefficients, then the decoder itself.
jpeg_release :: (d: *Jpeg_Decoder) {
    for 0..JPEG_MAX_COMPONENTS - 1 {
        if d.comps[it].plane free(d.comps[it].plane);
        if d.comps[it].coefs free(d.comps[it].coefs);
    }

    free(d);
}

// Reads a big-endian 16-bit value at `p`.
jpeg_be16 :: inline (p: *u8) -> s32 {
    return ((cast(s32) p[0]) << 8) | p[1];
}

// Walks the marker segments after SOI. Returns an empty string on success.
jpeg_read_segments :: (d: *Jpeg_Decoder, max_pixels: s64) -> string {
    while true {
        while d.pos < d.end && d.data[d.pos] != 0xFF d.pos += 1;
        while d.pos < d.end && d.data[d.pos] == 0xFF d.pos += 1;
        if d.pos >= d.end break;

        code := d.data[d.pos];

        d.pos += 1;
        if code == 0 || code == 1 || (code >= 0xD0 && code <= 0xD7) continue;
        if code == 0xD8 return "JPEG has more than one start marker";

        unsupported := jpeg_unsupported_process(code);
        if unsupported.count return unsupported;
        if code == 0xD9 break;

        if d.pos + 2 > d.end return "truncated JPEG";

        length := cast(s64) jpeg_be16(d.data + d.pos);
        if length < 2 || d.pos + length > d.end return "truncated JPEG";

        segment := d.data + d.pos + 2;
        size := length - 2;
        next := d.pos + length;

        error := "";

        if code == 0xC0 || code == 0xC1 || code == 0xC2 {
            error = jpeg_read_frame(d, segment, size, code == 0xC2, max_pixels);
        } else if code == 0xC4 {
            error = jpeg_read_huffman_tables(d, segment, size);
        } else if code == 0xDB {
            error = jpeg_read_quant_tables(d, segment, size);
        } else if code == 0xDD {
            if size < 2 return "bad restart interval segment";
            d.restart_interval = jpeg_be16(segment);
        } else if code == 0xDC {
            if !d.frame_seen || d.scans != 1 || d.dnl_seen || d.pos - 1 != d.dnl_at return "DNL must follow the first JPEG scan exactly once";
            if size < 2 || jpeg_be16(segment) != d.height return "bad JPEG line count";
            d.dnl_seen = true;
        } else if code == 0xE0 {
            if size >= 14 && segment[0] == #char "J" && segment[1] == #char "F" && segment[2] == #char "I" && segment[3] == #char "F" && segment[4] == 0 d.jfif_seen = true;
        } else if code == 0xEE {
            if size >= 12 && segment[0] == #char "A" && segment[1] == #char "d" && segment[2] == #char "o" && segment[3] == #char "b" && segment[4] == #char "e" {
                d.adobe_seen = true;
                d.adobe_transform = segment[11];
            }
        } else if code == 0xDA {
            d.pos = next;
            error = jpeg_read_scan(d, segment, size);
            if error.count return error;
            continue;
        } else if !(code >= 0xE0 && code <= 0xEF) && code != 0xFE {
            return "unsupported JPEG marker";
        }

        if error.count return error;

        d.pos = next;
    }

    if !d.frame_seen return "JPEG has no frame header";
    if d.scans == 0 return "JPEG has no image data";
    if d.dnl_at >= 0 && !d.dnl_seen return "JPEG line count was not reached";
    if d.progressive jpeg_finish_progressive(d);

    return "";
}

// Reads a DQT segment into the decoder's quantization tables. Returns an empty string or the error.
jpeg_read_quant_tables :: (d: *Jpeg_Decoder, segment: *u8, size: s64) -> string {
    at: s64 = 0;
    while at < size {
        precision := segment[at] >> 4;
        id := segment[at] & 15;

        at += 1;
        if id > 3 || precision > 1 return "bad quantization table";

        entry_size: s64 = ifx precision == 0 then 1 else 2;
        if at + 64 * entry_size > size return "bad quantization table";

        for 0..63 {
            if precision == 0 {
                d.quant_tables[id][it] = segment[at + it];
            } else {
                d.quant_tables[id][it] = jpeg_be16(segment + at + it * 2);
            }

            if d.quant_tables[id][it] == 0 return "bad quantization table";
        }

        d.quant_defined[id] = true;
        at += 64 * entry_size;
    }

    return "";
}

// Reads a DHT segment and builds each table it defines. Returns an empty string or the error.
jpeg_read_huffman_tables :: (d: *Jpeg_Decoder, segment: *u8, size: s64) -> string {
    at: s64 = 0;
    while at < size {
        if at + 17 > size return "bad Huffman table";

        is_ac := (segment[at] >> 4) == 1;
        id := segment[at] & 15;

        if (segment[at] >> 4) > 1 || id > 3 return "bad Huffman table";

        counts := segment + at + 1;
        total: s64 = 0;

        for 0..15 total += counts[it];
        if total > 256 || at + 17 + total > size return "bad Huffman table";

        table: *Jpeg_Huffman = ifx is_ac then *d.ac_tables[id] else *d.dc_tables[id];
        if !jpeg_build_huffman(table, counts, segment + at + 17, is_ac) return "bad Huffman table";

        at += 17 + total;
    }

    return "";
}

// Reads only marker framing through the first entropy segment, before allocating planes.
// For example, a zero-height SOF followed by a one-line DNL allocates one line, not zero.
jpeg_resolve_height :: (data: *u8, end: s64, at: s64, declared: s32) -> height: s32, dnl_at: s64, error: string {
    height = declared;
    dnl_at = -1;
    entropy := false;
    bytes := string.{ end, data };

    while at < end {
        if entropy {
            at = Byte_Search.find(bytes, 0xFF, at);
            if at < 0 break;
        }

        if at >= end break;
        if data[at] != 0xFF return 0, -1, "bad JPEG marker framing";
        while at < end && data[at] == 0xFF at += 1;
        if at >= end break;

        code_at := at;
        code := data[at];

        at += 1;
        if entropy && (code == 0 || (code >= 0xD0 && code <= 0xD7)) continue;

        if entropy {
            if code != 0xDC break;
            if declared != 0 return 0, -1, "JPEG line count marker needs a zero frame height";
            if at + 4 > end || jpeg_be16(data + at) < 4 return 0, -1, "bad JPEG line count segment";

            if at + jpeg_be16(data + at) > end return 0, -1, "truncated JPEG line count segment";

            height = jpeg_be16(data + at + 2);
            if height == 0 return 0, -1, "JPEG has a zero line count";

            return height, code_at, "";
        }

        if code == 0xDC return 0, -1, "DNL precedes the first JPEG scan";
        if code == 0xD9 break;
        if code == 0 || code == 1 || (code >= 0xD0 && code <= 0xD8) continue;
        if at + 2 > end return 0, -1, "truncated JPEG";

        length := cast(s64) jpeg_be16(data + at);
        if length < 2 || at + length > end return 0, -1, "truncated JPEG";

        at += length;
        if code == 0xDA entropy = true;
    }

    if height == 0 return 0, -1, "JPEG deferred height has no DNL";

    return height, -1, "";
}

// The frame header fields every JPEG reader needs, checked for the same limits. `height` is 0 when
// a DNL marker defers it.
jpeg_frame_header :: (segment: *u8, size: s64) -> width: s32, height: s32, ncomp: s32, error: string {
    if size < 6 return 0, 0, 0, "bad frame header";
    if segment[0] != 8 return 0, 0, 0, "only 8-bit JPEG is supported";

    height := jpeg_be16(segment + 1);
    width := jpeg_be16(segment + 3);
    ncomp := cast(s32) segment[5];

    if width == 0 return 0, 0, 0, "JPEG has a zero dimension";
    if ncomp != 1 && ncomp != 3 && ncomp != 4 return 0, 0, 0, "unsupported number of JPEG components";
    if size != 6 + 3 * ncomp return 0, 0, 0, "bad frame header";

    for 0..ncomp - 1 {
        id := segment + 6 + it * 3;

        for previous: 0..it - 1 {
            if segment[6 + previous * 3] == id[0] return 0, 0, 0, "duplicate JPEG frame component";
        }

        h := id[1] >> 4;
        v := id[1] & 15;

        if h < 1 || h > 4 || v < 1 || v > 4 || id[2] > 3 return 0, 0, 0, "bad frame header";
    }

    return width, height, ncomp, "";
}

// The error for a start-of-frame marker of a process this decoder lacks, or "" for any other marker.
jpeg_unsupported_process :: (code: u8) -> string {
    if code == 0xC3 return "lossless JPEG is not supported";
    if code == 0xC5 || code == 0xC6 || code == 0xC7 || code == 0xCD || code == 0xCE || code == 0xCF || code == 0xDE || code == 0xDF return "hierarchical JPEG is not supported";
    if code == 0xC9 || code == 0xCA || code == 0xCB || code == 0xCC return "arithmetic-coded JPEG is not supported";
    if code == 0xC8 return "unsupported JPEG process";

    return "";
}

// Reads the size and component count from the first frame header without decoding or allocating.
// `max_pixels` is checked as `decode_jpeg` checks it.
jpeg_read_info :: (data: [] u8, max_pixels: s64) -> info: Image_Info, ok: bool, error: string {
    if data.count < 4 || data[0] != 0xFF || data[1] != 0xD8 return .{}, false, "not a JPEG image";

    at: s64 = 2;

    while true {
        while at < data.count && data[at] != 0xFF at += 1;
        while at < data.count && data[at] == 0xFF at += 1;
        if at >= data.count break;

        code := data[at];

        at += 1;
        if code == 0 || code == 1 || (code >= 0xD0 && code <= 0xD7) continue;
        if code == 0xD8 return .{}, false, "JPEG has more than one start marker";

        unsupported := jpeg_unsupported_process(code);
        if unsupported.count return .{}, false, unsupported;
        if code == 0xD9 || code == 0xDA break;
        if at + 2 > data.count return .{}, false, "truncated JPEG";

        length := cast(s64) jpeg_be16(data.data + at);
        if length < 2 || at + length > data.count return .{}, false, "truncated JPEG";

        if code == 0xC0 || code == 0xC1 || code == 0xC2 {
            width, height, ncomp, error := jpeg_frame_header(data.data + at + 2, length - 2);
            if error.count return .{}, false, error;

            if height == 0 {
                resolved, _, height_error := jpeg_resolve_height(data.data, data.count, at + length, 0);
                if height_error.count return .{}, false, height_error;
                height = resolved;
            }

            if cast(s64) width * height > max_pixels return .{}, false, "image is larger than the pixel limit";

            return .{ .JPEG, width, height, ncomp }, true, "";
        }

        at += length;
    }

    return .{}, false, "JPEG has no frame header";
}

// Reads the SOF segment: the size, the components and their sampling, checked against
// `max_pixels`, and allocates the sample planes. Returns an empty string or the error.
jpeg_read_frame :: (d: *Jpeg_Decoder, segment: *u8, size: s64, progressive: bool, max_pixels: s64) -> string {
    if d.frame_seen return "JPEG has more than one frame";

    width, height, ncomp, header_error := jpeg_frame_header(segment, size);
    if header_error.count return header_error;

    resolved, dnl_at, height_error := jpeg_resolve_height(d.data, d.end, d.pos + size + 2, height);
    if height_error.count return height_error;

    height = resolved;
    d.dnl_at = dnl_at;
    if cast(s64) width * height > max_pixels return "image is larger than the pixel limit";

    hmax: s32 = 1;
    vmax: s32 = 1;

    for 0..ncomp - 1 {
        c := *d.comps[it];
        c.id = segment[6 + it * 3];

        for level: 0..63 c.bit_levels[level] = -1;

        c.h = segment[7 + it * 3] >> 4;
        c.v = segment[7 + it * 3] & 15;
        c.quant_id = segment[8 + it * 3];

        if ncomp == 1 {
            c.h = 1;
            c.v = 1;
        }

        hmax = max(hmax, c.h);
        vmax = max(vmax, c.v);
    }

    d.width = width;
    d.height = height;
    d.ncomp = ncomp;
    d.hmax = hmax;
    d.vmax = vmax;
    d.progressive = progressive;
    d.mcus_x = (width + 8 * hmax - 1) / (8 * hmax);
    d.mcus_y = (height + 8 * vmax - 1) / (8 * vmax);

    for 0..ncomp - 1 {
        c := *d.comps[it];
        c.width = (width * c.h + hmax - 1) / hmax;
        c.height = (height * c.v + vmax - 1) / vmax;
        c.blocks_w = (c.width + 7) / 8;
        c.blocks_h = (c.height + 7) / 8;
        c.alloc_w = d.mcus_x * c.h;
        c.alloc_h = d.mcus_y * c.v;
        c.stride = cast(s64) c.alloc_w * 8;

        samples := c.stride * c.alloc_h * 8;

        c.plane = alloc(samples);
        memset(c.plane, 128, samples);

        if progressive {
            coef_bytes := cast(s64) c.alloc_w * c.alloc_h * 128;
            c.coefs = alloc(coef_bytes);
            memset(c.coefs, 0, coef_bytes);
        }
    }

    d.frame_seen = true;

    return "";
}
