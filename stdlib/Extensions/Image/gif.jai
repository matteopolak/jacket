// What `decode_gif` may spend. A file that needs more fails with `.TOO_LARGE` before the excess is
// allocated, so a hostile header cannot make the decoder reserve memory.
//
// ```jai
// _, error := decode_gif(cast([] u8) "GIF89a\xff\xff\xff\xff\x00\x00\x00;", .{ max_bytes = 1 << 20 });
// assert(error.kind == .TOO_LARGE);
// ```
Gif_Limits :: struct {
    max_frames: s64 = 4096; // frames in the file
    max_bytes: s64 = 256 * 1024 * 1024; // pixel memory held at once: every frame, two working canvases and the frame being decoded
    max_pixels: s64 = DEFAULT_MAX_PIXELS; // pixels in the logical screen
}

// One step of an animation: the whole logical screen as it looks while the frame is shown.
Gif_Frame :: struct {
    image: Image; // RGBA8, `Gif.width` by `Gif.height`; pixels no frame has drawn yet are transparent
    delay_ms: s32; // how long to show it; 0 when the file gives no delay
}

// A decoded GIF. Free it with `free`.
Gif :: struct {
    width: s32;
    height: s32;
    loop_count: s32; // times to repeat after the first play, 0 for forever, -1 when the file has no loop block
    frames: [] Gif_Frame;
}

// One extension block at `at` (after its 0x21): a graphic control block sets the delay, disposal and
// transparent index of the next image, a NETSCAPE2.0 block the loop count, and any other is skipped.
// Returns the position after it and, when it is damaged, what is wrong with it.
gif_extension :: (data: [] u8, at: s64, gif: *Gif, delay_ms: *s32, disposal: *u8, transparent: *s64) -> s64, string {
    if at >= data.count return at, "truncated GIF extension";

    label := data[at];

    at += 1;

    if label == 0xf9 {
        if data.count - at < 6 || data[at] != 4 return at, "bad GIF graphic control block";

        disposal.* = (data[at + 1] >> 2) & 7;
        delay_ms.* = cast(s32) gif_word(data, at + 2) * 10;
        transparent.* = ifx (data[at + 1] & 1) != 0 then cast(s64) data[at + 4] else -1;

        return at + 6, "";
    }

    if label == 0xff && data.count - at >= 17 && data[at] == 11 && gif_is(.{ 11, data.data + at + 1 }, "NETSCAPE2.0") && data[at + 12] == 3 && data[at + 13] == 1 {
        gif.loop_count = cast(s32) gif_word(data, at + 14);
    }

    next, ok := skip_sub_blocks(data, at);
    if !ok return next, "truncated GIF extension";

    return next, "";
}

// Draws the image `indexes` (w by h, rows in the file's order) onto `canvas` with `table`'s colours.
// False when an index names a colour the table lacks.
gif_paint :: (canvas: [] u8, table: [] u8, indexes: [] u8, left: s64, top: s64, w: s64, h: s64, width: s64, height: s64, interlaced: bool, transparent: s64) -> bool {
    for row: 0..h - 1 {
        y := top + gif_row(row, h, interlaced);
        if y >= height continue;

        for x: 0..w - 1 {
            index := cast(s64) indexes[row * w + x];
            if index == transparent || left + x >= width continue;
            if index * 3 + 2 >= table.count return false;

            out := (y * width + left + x) * 4;
            canvas[out] = table[index * 3];
            canvas[out + 1] = table[index * 3 + 1];
            canvas[out + 2] = table[index * 3 + 2];
            canvas[out + 3] = 255;
        }
    }

    return true;
}

// Makes the w by h rectangle at `left`, `top` transparent, as far as it lies on the canvas.
gif_clear :: (canvas: [] u8, left: s64, top: s64, w: s64, h: s64, width: s64, height: s64) {
    for row: 0..h - 1 {
        y := top + row;
        if y >= height break;

        for x: 0..w - 1 {
            if left + x >= width break;

            out := (y * width + left + x) * 4;
            canvas[out] = 0;
            canvas[out + 1] = 0;
            canvas[out + 2] = 0;
            canvas[out + 3] = 0;
        }
    }
}

// Decodes every frame of a GIF (87a or 89a) into full-size RGBA8 canvases: each frame's pixels are
// drawn over the previous canvas, with transparency and the file's disposal methods applied (clear
// to transparent, or restore the canvas from before the frame). Frame rectangles that run outside
// the screen are clipped. Interlaced and local-palette frames are supported; comment, plain-text and
// unknown extensions are skipped, and the file may end after any complete frame without the trailer.
//
// `limits` bounds the work, and a file past a limit fails with `.TOO_LARGE`. Damaged data (a bad LZW
// code, a pixel past the colour table, a cut inside a frame) fails with `.CORRUPT`, other input with
// `.UNKNOWN_FORMAT`; on any failure nothing is allocated for the caller.
//
// ```jai
// bytes := cast([] u8) "GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00;";
// gif, error := decode_gif(bytes);
// defer free(*gif);
// assert(error.kind == .NONE && gif.frames.count == 1);
// assert(gif.frames[0].image.pixels[0] == 255 && gif.frames[0].image.pixels[3] == 255);
//
// _, limited := decode_gif(bytes, .{ max_frames = 0 });
// assert(limited.kind == .TOO_LARGE);
// ```
decode_gif :: (data: [] u8, limits := Gif_Limits.{}) -> Gif, Image_Error {
    if data.count < 13 || (!gif_is(data, "GIF87a") && !gif_is(data, "GIF89a")) return .{}, .{ .UNKNOWN_FORMAT, "not a GIF" };

    width := cast(s64) gif_word(data, 6);
    height := cast(s64) gif_word(data, 8);
    packed := data[10];
    at: s64 = 13;

    if width == 0 || height == 0 return .{}, .{ .CORRUPT, "GIF screen is empty" };
    if width * height > limits.max_pixels return .{}, .{ .TOO_LARGE, "GIF screen has more pixels than the limit" };

    canvas_bytes := width * height * 4;
    if canvas_bytes > limits.max_bytes / 2 return .{}, .{ .TOO_LARGE, "GIF screen needs more memory than the limit" };

    global: [] u8;

    if (packed & 0x80) != 0 {
        colors := 2 << (packed & 7);
        if data.count - at < colors * 3 return .{}, .{ .CORRUPT, "truncated GIF colour table" };

        global = .{ colors * 3, data.data + at };
        at += colors * 3;
    }

    gif: Gif;
    gif.width = cast(s32) width;
    gif.height = cast(s32) height;
    gif.loop_count = -1;

    canvas := NewArray(canvas_bytes, u8);
    before := NewArray(canvas_bytes, u8);
    frames: [..] Gif_Frame;

    defer array_free(canvas);
    defer array_free(before);

    // Graphic control state, which applies to the next image only.
    delay_ms: s32;
    disposal: u8;
    transparent := -1;

    while at < data.count {
        block := data[at];

        at += 1;

        if block == 0x3b break;

        if block == 0x21 {
            problem: string;
            at, problem = gif_extension(data, at, *gif, *delay_ms, *disposal, *transparent);
            if problem.count return gif_fail(*frames, .{ .CORRUPT, problem });

            continue;
        }

        if block != 0x2c return gif_fail(*frames, .{ .CORRUPT, "unknown GIF block" });
        if data.count - at < 9 return gif_fail(*frames, .{ .CORRUPT, "truncated GIF image descriptor" });

        left := cast(s64) gif_word(data, at);
        top := cast(s64) gif_word(data, at + 2);
        w := cast(s64) gif_word(data, at + 4);
        h := cast(s64) gif_word(data, at + 6);
        flags := data[at + 8];

        at += 9;

        if w == 0 || h == 0 return gif_fail(*frames, .{ .CORRUPT, "GIF frame is empty" });

        if frames.count >= limits.max_frames return gif_fail(*frames, .{ .TOO_LARGE, "GIF has more frames than the limit" });
        if w * h > limits.max_pixels return gif_fail(*frames, .{ .TOO_LARGE, "GIF frame has more pixels than the limit" });
        if (cast(s64) frames.count + 3) * canvas_bytes + w * h > limits.max_bytes return gif_fail(*frames, .{ .TOO_LARGE, "GIF frames need more memory than the limit" });

        table := global;

        if (flags & 0x80) != 0 {
            colors := 2 << (flags & 7);
            if data.count - at < colors * 3 return gif_fail(*frames, .{ .CORRUPT, "truncated GIF colour table" });

            table = .{ colors * 3, data.data + at };
            at += colors * 3;
        }

        if table.count == 0 return gif_fail(*frames, .{ .CORRUPT, "GIF frame has no colour table" });

        if at >= data.count return gif_fail(*frames, .{ .CORRUPT, "truncated GIF image data" });

        min_code := cast(s64) data[at];

        at += 1;

        if min_code < 2 || min_code > 8 return gif_fail(*frames, .{ .CORRUPT, "bad GIF code size" });

        indexes := NewArray(w * h, u8);
        next, ok := lzw_decode(data, at, min_code, indexes);

        defer array_free(indexes);
        if !ok return gif_fail(*frames, .{ .CORRUPT, "damaged GIF image data" });

        at = next;

        if disposal == 3 memcpy(before.data, canvas.data, canvas_bytes);

        interlaced := (flags & 0x40) != 0;

        if !gif_paint(canvas, table, indexes, left, top, w, h, width, height, interlaced, transparent) return gif_fail(*frames, .{ .CORRUPT, "GIF pixel is outside the colour table" });

        frame: Gif_Frame;
        frame.image = make_image(gif.width, gif.height, .RGBA8);
        frame.delay_ms = delay_ms;
        memcpy(frame.image.pixels.data, canvas.data, canvas_bytes);
        array_add(*frames, frame);

        if disposal == 2 {
            gif_clear(canvas, left, top, w, h, width, height);
        } else if disposal == 3 {
            memcpy(canvas.data, before.data, canvas_bytes);
        }

        delay_ms = 0;
        disposal = 0;
        transparent = -1;
    }

    if frames.count == 0 return gif_fail(*frames, .{ .CORRUPT, "GIF has no frames" });

    gif.frames = frames;

    return gif, .{};
}

// Frees every frame and empties the GIF.
//
// ```jai
// gif: Gif;
// free(*gif);
// assert(gif.frames.count == 0);
// ```
free :: (gif: *Gif) {
    for gif.frames free(*it.image);
    array_free(gif.frames);
    gif.* = .{};
}

#scope_file

gif_fail :: (frames: *[..] Gif_Frame, error: Image_Error) -> Gif, Image_Error {
    for frames.* free(*it.image);
    array_free(frames.*);

    return .{}, error;
}

gif_is :: (data: [] u8, tag: string) -> bool {
    if data.count < tag.count return false;

    for 0..tag.count - 1 if data[it] != tag[it] return false;

    return true;
}

gif_word :: (data: [] u8, at: s64) -> u16 {
    return cast(u16) data[at] | ((cast(u16) data[at + 1]) << 8);
}

// Where frame row `row` of `height` is drawn: interlaced files store rows 0, 8, ...; 4, 12, ...;
// then 2, 6, ...; then the odd ones.
gif_row :: (row: s64, height: s64, interlaced: bool) -> s64 {
    if !interlaced return row;

    passes := s64.[0, 4, 2, 1];
    steps := s64.[8, 8, 4, 2];
    seen := row;

    for pass: 0..3 {
        rows := (height - passes[pass] + steps[pass] - 1) / steps[pass];
        if passes[pass] >= height rows = 0;

        if seen < rows return passes[pass] + seen * steps[pass];

        seen -= rows;
    }

    return row;
}

// Past the sub-blocks that start at `at`; false when the data ends first.
skip_sub_blocks :: (data: [] u8, start: s64) -> s64, bool {
    at := start;

    while at < data.count {
        size := cast(s64) data[at];

        at += 1;

        if size == 0 return at, true;
        if data.count - at < size return at, false;

        at += size;
    }

    return at, false;
}

// Reads the LZW sub-blocks at `start` into `output` (palette indexes). The stream may end early
// only at the end code; a frame whose data stops short, uses a code the dictionary does not have
// yet, or carries more pixels than the frame holds fails. A stream that fills the frame may leave
// out its end code. Returns the offset after the data's terminating block.
lzw_decode :: (data: [] u8, start: s64, min_code: s64, output: [] u8) -> s64, bool {
    clear := 1 << min_code;
    end := clear + 1;
    prefix: [4096] u16;
    suffix: [4096] u8;
    first: [4096] u8; // the first byte of each code's string, for the "code not yet defined" case
    length: [4096] s32;

    for i: 0..clear - 1 {
        suffix[i] = cast(u8) i;
        first[i] = cast(u8) i;
        length[i] = 1;
    }

    size := min_code + 1;
    next := end + 1;
    previous := -1;
    written: s64;
    accumulator: u32;
    held: s64;
    at := start;
    finished := false;

    while !finished {
        if at >= data.count return at, false;

        block := cast(s64) data[at];

        at += 1;

        if block == 0 break;
        if data.count - at < block return at, false;

        for byte: 0..block - 1 {
            accumulator |= (cast(u32) data[at + byte]) << held;
            held += 8;

            while held >= size && !finished {
                code := cast(s64) (accumulator & ((1 << size) - 1));

                accumulator >>= size;
                held -= size;

                if code == clear {
                    size = min_code + 1;
                    next = end + 1;
                    previous = -1;
                    continue;
                }

                if code == end {
                    finished = true;
                    break;
                }

                if previous < 0 {
                    if code >= clear return at, false;
                } else if code > next || (code == next && next >= 4096) {
                    return at, false;
                }

                // The string for `code`; a code equal to `next` is the previous string plus its own first byte.
                string_code := code;
                extra := false;

                if code == next {
                    string_code = previous;
                    extra = true;
                }

                count := cast(s64) length[string_code] + ifx extra then 1 else 0;
                if written + count > output.count return at, false;

                // Write the string backwards from its last byte.
                cursor := written + count - 1;

                if extra {
                    output[cursor] = first[string_code];
                    cursor -= 1;
                }

                walk := string_code;

                while true {
                    output[cursor] = suffix[walk];
                    cursor -= 1;
                    if walk < clear break;

                    walk = prefix[walk];
                }

                head := output[written];

                if previous >= 0 && next < 4096 {
                    prefix[next] = cast(u16) previous;
                    suffix[next] = head;
                    first[next] = first[previous];
                    length[next] = length[previous] + 1;
                    next += 1;

                    if next == (1 << size) && size < 12 size += 1;
                }

                written += count;
                previous = code;
            }

            if finished break;
        }

        at += block;
    }

    // Whatever follows the end code is padding; read on to the terminating block.
    if finished {
        ok: bool;
        at, ok = skip_sub_blocks(data, at);
        if !ok return at, false;
    }

    return at, written == output.count;
}
