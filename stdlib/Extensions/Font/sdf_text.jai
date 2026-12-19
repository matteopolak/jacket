// Shaped text for SDF glyphs: a string laid out once, in ems, with its glyphs by the shaper's ids, so a
// renderer that scales one glyph to every size (`get_sdf_glyph`) draws ligatures, marks, kerning and
// right-to-left scripts as the font means them.

#scope_export

// The font of a string shaped by `shaped_sdf_run` from byte `start` on, up to the next span's start.
Font_Span :: struct {
    start: int;
    font: Font_Id;
}

// One visible glyph of an `Sdf_Run`. At font size `s`, its pen is `x * s` right of the run's left edge
// and `y * s` above the baseline; draw `glyph` from there as `get_sdf_glyph` describes.
Sdf_Placed_Glyph :: struct {
    x: float;
    y: float; // where a shaper lifts a mark
    cluster: int; // the position in the run's `clusters` of the text it draws
    glyph: Sdf_Glyph;
}

// A string laid out once for SDF glyphs, every length in ems. The string is split into runs of one
// direction (UAX #9), each run where its span's font, or a fallback, supplies the glyphs, and each
// piece of a font file is shaped by HarfBuzz; other fonts are laid out a code point at a time. Glyphs
// and clusters are in the order they show, left to right; a cluster's `start` and `end` are bytes of
// `text`, and its `x` and `width` are ems.
Sdf_Run :: struct {
    text: string; // a copy; the run is looked up by a hash of it
    spans: [] Font_Span;
    direction: Unicode_Text.Text_Direction;
    rtl: bool; // its first paragraph reads right to left: the side a line of it starts on
    width: float;
    glyphs: [..] Sdf_Placed_Glyph;
    clusters: [..] Text_Cluster;
}

// The SDF run for `string_to_shape`: from the cache, or shaped now. A string too long to keep gets a
// run in temporary storage. The run is good until the cache is next cleared (`reset_atlas_if_full`
// among others), so use it at once.
//
// - text: the text system holding the fonts and the SDF atlas.
// - string_to_shape: one line of UTF-8 text; bytes that are not UTF-8 show as `.notdef` glyphs.
// - spans: the fonts, by where each starts; the first applies from byte 0. Empty means `.SANS`.
// - direction: the paragraph's direction; `.AUTO` takes it from the first strong character.
//
// ```jai
// text: Text_System;
// defer free(*text);
// add_synthetic_font(*text);
//
// run := shaped_sdf_run(*text, "abc", .[.{ 0, .SANS }]);
// assert(run.clusters.count == 3 && run.width > 0);
// ```
shaped_sdf_run :: (text: *Text_System, string_to_shape: string, spans: [] Font_Span, direction := Unicode_Text.Text_Direction.AUTO) -> *Sdf_Run {
    keep := string_to_shape.count <= TEXT_RUN_BYTES_MAX && spans.count <= SDF_RUN_SPANS_MAX;
    key: u64;

    if keep {
        key = sdf_run_key(string_to_shape, spans, direction);
        found := table_find_pointer(*text.sdf_runs, key);

        if found && same_sdf_run(found.*, string_to_shape, spans, direction) return found.*;
    }

    allocator := temp;

    if keep {
        if !text.run_allocator.proc text.run_allocator = context.allocator;
        allocator = text.run_allocator;
    }

    // One block holds the run, its spans and its copy of the text.
    spans_size := spans.count * size_of(Font_Span);
    run := cast(*Sdf_Run) alloc(size_of(Sdf_Run) + spans_size + string_to_shape.count, allocator);

    Initialize(run);
    run.glyphs.allocator = allocator;
    run.clusters.allocator = allocator;
    run.direction = direction;

    spans_copy := cast(*Font_Span) (run + 1);
    text_copy := cast(*u8) spans_copy + spans_size;

    memcpy(spans_copy, spans.data, spans_size);
    memcpy(text_copy, string_to_shape.data, string_to_shape.count);
    run.spans = .{ spans.count, spans_copy };
    run.text = .{ string_to_shape.count, text_copy };

    shape_sdf(text, run);

    if keep {
        old := table_find_pointer(*text.sdf_runs, key);
        if old free_sdf_run(text, old.*);
        else if text.sdf_runs.count >= TEXT_RUNS_MAX clear_runs(text);

        table_set(*text.sdf_runs, key, run);
    }

    return run;
}

// The SDF glyph a shaper names: glyph `glyph_index` of `font` (not a code point), rasterized into the SDF
// atlas on first use. `.notdef` when the font has no such glyph.
//
// - text: the text system holding the fonts and the SDF atlas.
// - glyph_index: the glyph's number in the font.
// - font: the font it belongs to.
//
// ```jai
// text: Text_System;
// defer free(*text);
// add_synthetic_font(*text);
//
// glyph := get_sdf_glyph_by_index(*text, 0, .SANS);
// assert(!glyph.visible); // a synthetic font draws nothing
// ```
get_sdf_glyph_by_index :: (text: *Text_System, glyph_index: u32, font: Font_Id = .SANS) -> Sdf_Glyph {
    index := font_index(text, font);
    key := (cast(u64) 1 << 63) | (cast(u64) index << 32) | glyph_index;
    found := table_find_pointer(*text.sdf_glyphs, key);

    if found return found.*;

    glyph := rasterize_sdf_index(text, index, glyph_index);

    // A full atlas gives an empty glyph that the next frame retries; do not keep it.
    if !text.sdf_atlas.full table_set(*text.sdf_glyphs, key, glyph);

    return glyph;
}

#scope_module

SDF_RUN_SPANS_MAX :: 16; // runs with more fonts are shaped for one use and not kept

same_sdf_run :: (run: *Sdf_Run, s: string, spans: [] Font_Span, direction: Unicode_Text.Text_Direction) -> bool {
    if run.text != s || run.direction != direction || run.spans.count != spans.count return false;

    for spans {
        if it.start != run.spans[it_index].start || it.font != run.spans[it_index].font return false;
    }

    return true;
}

sdf_run_key :: (s: string, spans: [] Font_Span, direction: Unicode_Text.Text_Direction) -> u64 {
    hash: u64 = 14695981039346656037;

    for 0..s.count - 1 {
        hash = (hash ^ s.data[it]) * 1099511628211;
    }

    for spans {
        hash = (hash ^ cast(u64) it.start) * 1099511628211;
        hash = (hash ^ cast(u64) it.font) * 1099511628211;
    }

    return (hash ^ cast(u64) direction) * 1099511628211;
}

free_sdf_run :: (text: *Text_System, run: *Sdf_Run) {
    array_free(run.glyphs);
    array_free(run.clusters);
    free(run, text.run_allocator);
}

// Lays out `run.text` into the run's glyphs and clusters.
shape_sdf :: (text: *Text_System, run: *Sdf_Run) {
    s := run.text;
    levels, error := Unicode_Text.bidi_levels(s, run.direction);

    defer Unicode_Text.free(*levels);

    lines: [..] Unicode_Text.Bidi_Run;
    lines.allocator = temp;

    // Text that is not UTF-8 is laid out left to right, a byte at a time where it is broken.
    if error.kind == .NONE {
        if levels.paragraphs.count run.rtl = (levels.paragraphs[0].level & 1) != 0;

        for levels.paragraphs Unicode_Text.bidi_runs(levels, it.start, it.end, *lines);
    } else {
        run.rtl = run.direction == .RIGHT_TO_LEFT;
        array_add(*lines, .{ start = 0, end = s.count });
    }

    pen := 0.0;

    for line: lines {
        rtl := (line.level & 1) != 0;
        pieces := sdf_pieces(text, run, line.start, line.end);

        for 0..pieces.count - 1 {
            piece := pieces[ifx rtl then pieces.count - 1 - it else it];

            if piece.kind == .TEXT && shapes(text.fonts[piece.font]) && error.kind == .NONE {
                pen = shape_sdf_piece(text, run, piece, rtl, pen);
            } else {
                pen = place_sdf_code_points(text, run, piece, rtl, pen);
            }
        }
    }

    run.width = pen;
}

// The pieces of bytes `start` to `end`: split where a span starts, then as `split_into_pieces` splits.
sdf_pieces :: (text: *Text_System, run: *Sdf_Run, start: int, end: int) -> [..] Shaping_Piece {
    pieces: [..] Shaping_Piece;
    pieces.allocator = temp;

    for span, k: run.spans {
        from := ifx k == 0 then 0 else span.start;
        to := ifx k + 1 < run.spans.count then run.spans[k + 1].start else run.text.count;

        from = max(from, start);
        to = min(to, end);

        if from < to {
            for split_into_pieces(text, run.text, from, to, font_index(text, span.font)) array_add(*pieces, it);
        }
    }

    if !run.spans.count {
        for split_into_pieces(text, run.text, start, end, font_index(text, .SANS)) array_add(*pieces, it);
    }

    return pieces;
}

// Shapes one piece with HarfBuzz from `pen`, in ems, adding its glyphs and clusters to `run`, and returns
// the pen after it.
shape_sdf_piece :: (text: *Text_System, run: *Sdf_Run, piece: Shaping_Piece, rtl: bool, pen: float) -> float {
    if !text.shaping text.shaping = hb_buffer_create();

    shaper := shaper_of(text.fonts[piece.font]);
    buffer := text.shaping;
    s := run.text;
    to_ems := 1.0 / (64.0 * SDF_PIXELS);

    // Positions come in 64ths of a pixel at the SDF size.
    hb_font_set_scale(shaper, SDF_PIXELS * 64, SDF_PIXELS * 64);
    hb_buffer_clear_contents(buffer);
    hb_buffer_add_utf8(buffer, s.data, cast(s32) s.count, cast(u32) piece.start, cast(s32) (piece.end - piece.start));
    hb_buffer_set_direction(buffer, ifx rtl then hb_direction_t.RTL else .LTR);
    hb_buffer_guess_segment_properties(buffer);
    hb_shape(shaper, buffer, null, 0);

    count: u32;
    infos := hb_buffer_get_glyph_infos(buffer, *count);
    positions := hb_buffer_get_glyph_positions(buffer, *count);
    first_cluster := run.clusters.count;
    font := font_id(piece.font);

    for 0..cast(int) count - 1 {
        info := infos[it];
        position := positions[it];
        advance := position.x_advance * to_ems;
        start := cast(int) info.cluster;

        // Glyphs of one cluster are next to each other: they widen one cluster.
        last := ifx run.clusters.count > first_cluster then *run.clusters[run.clusters.count - 1] else null;

        if last && last.start == start {
            last.width += advance;
        } else {
            array_add(*run.clusters, .{ start = start, x = pen, width = advance, rtl = rtl });
        }

        glyph := get_sdf_glyph_by_index(text, info.codepoint, font);

        if glyph.visible {
            placed := Sdf_Placed_Glyph.{ x = pen + position.x_offset * to_ems, y = position.y_offset * to_ems, cluster = run.clusters.count - 1, glyph = glyph };
            array_add(*run.glyphs, placed);
        }

        pen += advance;
    }

    end_clusters(run, first_cluster, piece.end);

    return pen;
}

// Lays out one piece a code point at a time from `pen`, in ems: for fonts HarfBuzz cannot read, tabs,
// control characters and bytes that are not UTF-8.
place_sdf_code_points :: (text: *Text_System, run: *Sdf_Run, piece: Shaping_Piece, rtl: bool, pen: float) -> float {
    starts: [..] int;
    starts.allocator = temp;

    i := piece.start;

    while i < piece.end {
        array_add(*starts, i);

        _, size := decode_at(run.text, i);

        i += size;
    }

    first_cluster := run.clusters.count;
    font := font_id(piece.font);

    for 0..starts.count - 1 {
        start := starts[ifx rtl then starts.count - 1 - it else it];
        code := decode_at(run.text, start);
        glyph := get_sdf_glyph(text, code, font);

        array_add(*run.clusters, .{ start = start, x = pen, width = glyph.advance, rtl = rtl });

        if glyph.visible array_add(*run.glyphs, .{ x = pen, cluster = run.clusters.count - 1, glyph = glyph });

        pen += glyph.advance;
    }

    end_clusters(run, first_cluster, piece.end);

    return pen;
}

// Each cluster from `first` on ends where the next one in the text starts, or at `end`.
end_clusters :: (run: *Sdf_Run, first: int, end: int) {
    clusters := array_view(run.clusters, first, run.clusters.count - first);

    for *cluster: clusters {
        cluster.end = end;

        for clusters {
            if it.start > cluster.start && it.start < cluster.end cluster.end = it.start;
        }
    }
}
