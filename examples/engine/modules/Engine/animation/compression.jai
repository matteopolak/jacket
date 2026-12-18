// Clip compression: fewer keys and smaller keys.
//
// `compress_clip` first drops keys that linear interpolation of their neighbours reproduces within
// an error bound (keeping the first and last key of every channel), then quantizes what is left
// with `Extensions/Pack`: times to 16-bit unorms of the clip duration, translations and scales to
// 16-bit unorms per axis inside the channel's own range, and rotations with the smallest-three
// scheme (the largest component is dropped and rebuilt from the unit length, the other three take
// 15 bits each plus 2 bits for which one was dropped: 48 bits in all). Cubic channels are baked to
// linear keys first.
// A compressed clip samples like any other.

// How much error compression may introduce.
Compression_Options :: struct {
    translation_error: float = 0.001; // distance, in the skeleton's units
    rotation_error: float = 0.0005; // distance between unit quaternions as 4-vectors (about the angle in radians)
    scale_error: float = 0.001;
    reduce_keys := true;
    bake_step: float = 1.0 / 30; // seconds between keys when baking cubic channels
}

// What a compression did, for tests and the editor's inspector.
Compression_Report :: struct {
    keys_before: s64;
    keys_after: s64;
    bytes_before: s64;
    bytes_after: s64;
}

// A compressed copy of `clip`; the original is untouched. Free the result with `release_asset`.
//
// ```jai
// clip := make_demo_walk_clip();
// defer release_asset(*clip);
// small, report := compress_clip(*clip);
// defer release_asset(*small);
// assert(report.bytes_after < report.bytes_before);
// assert(small.compressed);
// ```
compress_clip :: (clip: *Animation_Clip, options := Compression_Options.{}) -> Animation_Clip, Compression_Report {
    assert(!clip.compressed, "the clip is already compressed");

    result: Animation_Clip;
    result.duration = clip.duration;
    result.looping = clip.looping;
    result.compressed = true;

    report: Compression_Report;
    report.keys_before = key_count(clip);
    report.bytes_before = data_bytes(clip);

    times: [..] float;
    values: [..] Vec4;
    keep: [..] bool;

    defer {
        array_free(times);
        array_free(values);
        array_free(keep);
    }

    for *channel: clip.channels {
        times.count = 0;
        values.count = 0;
        gather_linear_keys(clip, channel, options, *times, *values);

        tolerance := tolerance_for(channel.kind, options);

        array_resize(*keep, times.count);
        for *keep it.* = true;

        if options.reduce_keys && channel.interpolation != .STEP {
            reduce_keys(channel.kind, times, values, keep, tolerance);
        }

        out: Clip_Channel;
        out.joint = channel.joint;
        out.kind = channel.kind;
        out.interpolation = ifx channel.interpolation == .STEP then Interpolation.STEP else .LINEAR;
        out.first_key = cast(s32) result.packed_times.count;
        out.first_value = cast(s32) result.packed_values.count;

        // The box translations and scales are quantized into.
        if channel.kind != .ROTATION {
            low := Vec3.{ FLOAT_MAX, FLOAT_MAX, FLOAT_MAX };
            high := Vec3.{ -FLOAT_MAX, -FLOAT_MAX, -FLOAT_MAX };

            for values if keep[it_index] {
                low = min(low, truncate(it));
                high = max(high, truncate(it));
            }

            out.range_min = low;
            out.range_extent = high - low;
        }

        for values if keep[it_index] {
            fraction := ifx clip.duration > 0 then times[it_index] / clip.duration else 0.0;
            array_add(*result.packed_times, Pack.pack_unorm16(fraction));
            pack_value(*result, channel.kind, out, it);
            out.key_count += 1;
        }

        array_add(*result.channels, out);
    }

    report.keys_after = key_count(*result);
    report.bytes_after = data_bytes(*result);

    return result, report;
}

// An uncompressed copy of a compressed clip (the quantized values, not the original ones).
decompress_clip :: (clip: *Animation_Clip) -> Animation_Clip {
    result: Animation_Clip;
    result.duration = clip.duration;
    result.looping = clip.looping;

    for *channel: clip.channels {
        out := channel.*;
        out.first_key = cast(s32) result.times.count;
        out.first_value = cast(s32) result.values.count;

        for k: 0..channel.key_count - 1 {
            array_add(*result.times, key_time(clip, channel, k));
            array_add(*result.values, key_value(clip, channel, k));
        }

        out.range_min = .{};
        out.range_extent = .{};
        array_add(*result.channels, out);
    }

    return result;
}

#scope_file

tolerance_for :: (kind: Channel_Kind, options: Compression_Options) -> float {
    if kind == {
        case .TRANSLATION; return options.translation_error;
        case .ROTATION; return options.rotation_error;
        case .SCALE; return options.scale_error;
    }

    return 0;
}

// The channel's keys as step or linear keys; cubic channels are sampled on a regular grid.
gather_linear_keys :: (clip: *Animation_Clip, channel: *Clip_Channel, options: Compression_Options, times: *[..] float, values: *[..] Vec4) {
    n := cast(s64) channel.key_count;

    if channel.interpolation != .CUBIC {
        for 0..n - 1 {
            array_add(times, key_time(clip, channel, it));
            array_add(values, key_value(clip, channel, it));
        }

        return;
    }

    first := key_time(clip, channel, 0);
    last := key_time(clip, channel, n - 1);
    steps := max(cast(s64) ceil((last - first) / max(options.bake_step, 0.0001)), 1);

    for 0..steps {
        t := ifx it == steps then last else first + (last - first) * cast(float) it / cast(float) steps;
        array_add(times, t);
        array_add(values, sample_channel(clip, channel, t));
    }
}

// How far `a` is from `b`, in the units the channel's tolerance is in.
value_distance :: (kind: Channel_Kind, a: Vec4, b: Vec4) -> float {
    if kind == .ROTATION {
        sign := ifx dot(a, b) < 0 then -1.0 else 1.0;
        return length(a - b * sign);
    }

    return length(truncate(a) - truncate(b));
}

// The value linear interpolation between keys `lo` and `hi` gives at `t`.
interpolate :: (kind: Channel_Kind, times: [] float, values: [] Vec4, lo: s64, hi: s64, t: float) -> Vec4 {
    span := times[hi] - times[lo];
    s := ifx span > 0 then (t - times[lo]) / span else 0.0;

    if kind == .ROTATION {
        a := values[lo];
        b := values[hi];
        q := nlerp(Quat.{ a.x, a.y, a.z, a.w }, Quat.{ b.x, b.y, b.z, b.w }, s);
        return .{ q.x, q.y, q.z, q.w };
    }

    return mix(values[lo], values[hi], s);
}

// Marks the keys that cannot be dropped: recursively keeps the key farthest from the line between
// the ends of its span while that distance exceeds the tolerance.
reduce_keys :: (kind: Channel_Kind, times: [] float, values: [] Vec4, keep: [] bool, tolerance: float) {
    n := times.count;
    if n <= 2 return;

    for *keep it.* = false;

    keep[0] = true;
    keep[n - 1] = true;

    Span :: struct {
        lo: s64;
        hi: s64;
    }

    stack: [..] Span;
    stack.allocator = temp;
    array_add(*stack, .{ 0, n - 1 });

    while stack.count {
        span := pop(*stack);
        worst := -1.0;
        worst_index: s64 = -1;

        for span.lo + 1..span.hi - 1 {
            error := value_distance(kind, values[it], interpolate(kind, times, values, span.lo, span.hi, times[it]));
            if error > worst {
                worst = error;
                worst_index = it;
            }
        }

        if worst_index >= 0 && worst > tolerance {
            keep[worst_index] = true;
            array_add(*stack, .{ span.lo, worst_index });
            array_add(*stack, .{ worst_index, span.hi });
        }
    }
}

INV_SQRT2 :: 0.70710678;

// Appends the three u16 of one key's value.
pack_value :: (clip: *Animation_Clip, kind: Channel_Kind, channel: Clip_Channel, v: Vec4) {
    if kind == .ROTATION {
        q := normalize_or(Quat.{ v.x, v.y, v.z, v.w }, Quat.IDENTITY);
        c := float.[q.x, q.y, q.z, q.w];

        largest := 0;

        for 1..3 if abs(c[it]) > abs(c[largest]) largest = it;

        sign := ifx c[largest] < 0 then -1.0 else 1.0;
        e: [3] u16;
        slot := 0;

        for 0..3 {
            if it == largest continue;
            e[slot] = cast(u16) Pack.quantize(c[it] * sign, -INV_SQRT2, INV_SQRT2, 15);
            slot += 1;
        }

        array_add(*clip.packed_values, e[0] | cast(u16) ((largest & 1) << 15));
        array_add(*clip.packed_values, e[1] | cast(u16) ((largest >> 1) << 15));
        array_add(*clip.packed_values, e[2]);

        return;
    }

    for 0..2 {
        extent := channel.range_extent.e[it];
        u := ifx extent > 0 then (v.e[it] - channel.range_min.e[it]) / extent else 0.0;
        array_add(*clip.packed_values, Pack.pack_unorm16(u));
    }
}

#scope_module

// Decodes key `k` of a compressed channel.
decode_packed_value :: (clip: *Animation_Clip, channel: *Clip_Channel, k: s64) -> Vec4 {
    base := channel.first_key * 3 + k * 3;
    a := clip.packed_values[base];
    b := clip.packed_values[base + 1];
    c := clip.packed_values[base + 2];

    if channel.kind == .ROTATION {
        largest := cast(s64) (((a >> 15) & 1) | (((b >> 15) & 1) << 1));
        e := u16.[a & 0x7FFF, b & 0x7FFF, c & 0x7FFF];

        q: [4] float;
        slot := 0;
        sum := 0.0;

        for 0..3 {
            if it == largest continue;
            q[it] = Pack.dequantize(e[slot], -INV_SQRT2, INV_SQRT2, 15);
            sum += q[it] * q[it];
            slot += 1;
        }

        q[largest] = sqrt(max(1 - sum, 0));

        return .{ q[0], q[1], q[2], q[3] };
    }

    u := float.[Pack.unpack_unorm16(a), Pack.unpack_unorm16(b), Pack.unpack_unorm16(c)];
    r := channel.range_min;

    return .{
        r.x + channel.range_extent.x * u[0],
        r.y + channel.range_extent.y * u[1],
        r.z + channel.range_extent.z * u[2],
        0,
    };
}
