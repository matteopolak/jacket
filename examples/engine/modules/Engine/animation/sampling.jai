// Sampling clips into poses, and combining poses: blends, additive differences and masks.

// `time` brought into [0, duration]: wrapped when looping, clamped otherwise.
//
// ```jai
// clip: Animation_Clip;
// defer release_asset(*clip);
// add_channel(*clip, 0, .SCALE, .LINEAR, .[0, 2], .[.{ 1, 1, 1, 0 }, .{ 1, 1, 1, 0 }]);
// assert(wrap_time(*clip, 2.5, true) == 0.5);
// assert(wrap_time(*clip, 2.5, false) == 2);
// ```
wrap_time :: (clip: *Animation_Clip, time: float, looping: bool) -> float {
    if clip.duration <= 0 return 0;
    if !looping return clamp(time, 0, clip.duration);

    t := time - clip.duration * floor(time / clip.duration);
    return ifx t >= clip.duration then 0.0 else t;
}

// The time of key `k` of a channel.
key_time :: inline (clip: *Animation_Clip, channel: *Clip_Channel, k: s64) -> float {
    if clip.compressed return Pack.unpack_unorm16(clip.packed_times[channel.first_key + k]) * clip.duration;
    return clip.times[channel.first_key + k];
}

// The value of key `k` of a channel (decoded if the clip is compressed). For cubic channels, the
// key's value, not its tangents.
key_value :: inline (clip: *Animation_Clip, channel: *Clip_Channel, k: s64) -> Vec4 {
    if clip.compressed return decode_packed_value(clip, channel, k);
    if channel.interpolation == .CUBIC return clip.values[channel.first_value + k * 3 + 1];
    return clip.values[channel.first_value + k];
}

// The channel's value at `time`: the last key's before the first and after the last. Rotations
// come back normalized.
//
// ```jai
// clip: Animation_Clip;
// defer release_asset(*clip);
// c := add_channel(*clip, 0, .TRANSLATION, .LINEAR, .[0, 1, 2], .[.{ 0, 0, 0, 0 }, .{ 2, 0, 0, 0 }, .{ 2, 4, 0, 0 }]);
// assert(sample_channel(*clip, *clip.channels[c], 0.5).x == 1);
// assert(sample_channel(*clip, *clip.channels[c], 1.5).y == 2);
// assert(sample_channel(*clip, *clip.channels[c], 9).y == 4);
// ```
sample_channel :: (clip: *Animation_Clip, channel: *Clip_Channel, time: float) -> Vec4 {
    n := cast(s64) channel.key_count;
    if n == 1 || time <= key_time(clip, channel, 0) return key_value(clip, channel, 0);
    if time >= key_time(clip, channel, n - 1) return key_value(clip, channel, n - 1);

    // The last key at or before `time`.
    low: s64 = 0;
    high := n - 1;

    while high - low > 1 {
        mid := (low + high) / 2;
        if key_time(clip, channel, mid) <= time low = mid;
        else high = mid;
    }

    k := low;
    t0 := key_time(clip, channel, k);
    t1 := key_time(clip, channel, k + 1);
    span := t1 - t0;

    if span <= 0.0000001 return key_value(clip, channel, k + 1);

    s := (time - t0) / span;
    rotation := channel.kind == .ROTATION;

    if channel.interpolation == .STEP return key_value(clip, channel, k);

    if channel.interpolation == .CUBIC {
        base := channel.first_value;
        p0 := clip.values[base + k * 3 + 1];
        m0 := clip.values[base + k * 3 + 2] * span;
        p1 := clip.values[base + (k + 1) * 3 + 1];
        m1 := clip.values[base + (k + 1) * 3] * span;

        s2 := s * s;
        s3 := s2 * s;
        v := p0 * (2 * s3 - 3 * s2 + 1) + m0 * (s3 - 2 * s2 + s) + p1 * (-2 * s3 + 3 * s2) + m1 * (s3 - s2);

        return ifx rotation then normalize_quat4(v) else v;
    }

    a := key_value(clip, channel, k);
    b := key_value(clip, channel, k + 1);

    if rotation {
        q := nlerp(Quat.{ a.x, a.y, a.z, a.w }, Quat.{ b.x, b.y, b.z, b.w }, s);
        return .{ q.x, q.y, q.z, q.w };
    }

    return mix(a, b, s);
}

normalize_quat4 :: (v: Vec4) -> Vec4 {
    q := normalize_or(Quat.{ v.x, v.y, v.z, v.w }, Quat.IDENTITY);
    return .{ q.x, q.y, q.z, q.w };
}

// Writes the clip at `time` into `pose` for every animated joint (looping or clamping by the
// clip's `looping`). Joints without channels keep what `pose` already holds.
//
// ```jai
// skeleton := make_demo_arm();
// defer release_asset(*skeleton);
// clip := make_demo_arm_clip();
// defer release_asset(*clip);
// pose := NewArray(3, Transform);
// defer array_free(pose);
// bind_pose(*skeleton, pose);
// sample_clip(*clip, 0, pose);
// assert(approx_equal(pose[1].rotation.w, 1, 0.0001));
// ```
sample_clip :: (clip: *Animation_Clip, time: float, pose: [] Transform) {
    sample_clip_at(clip, wrap_time(clip, time, clip.looping), pose);
}

// `sample_clip` for a time already inside [0, duration]: no wrapping, so the last frame of a clip
// that is played once is the clip's last key.
sample_clip_at :: (clip: *Animation_Clip, t: float, pose: [] Transform) {
    for *channel: clip.channels {
        if channel.joint < 0 || channel.joint >= pose.count continue;

        v := sample_channel(clip, channel, t);
        target := *pose[channel.joint];

        if channel.kind == {
            case .TRANSLATION; target.position = .{ v.x, v.y, v.z };
            case .ROTATION; target.rotation = .{ v.x, v.y, v.z, v.w };
            case .SCALE; target.scale = .{ v.x, v.y, v.z };
        }
    }
}

// `sample_clip` starting from the skeleton's bind pose, so un-animated joints stay in bind pose.
sample_clip :: (skeleton: *Skeleton, clip: *Animation_Clip, time: float, pose: [] Transform) {
    bind_pose(skeleton, pose);
    sample_clip(clip, time, pose);
}

// One joint of a clip at `t` (inside [0, duration]), starting from `base` for the properties the clip does not
// animate. Used to read the root joint for root motion without sampling everything.
sample_joint :: (clip: *Animation_Clip, joint: s32, t: float, base: Transform) -> Transform {
    result := base;

    for *channel: clip.channels {
        if channel.joint != joint continue;

        v := sample_channel(clip, channel, t);

        if channel.kind == {
            case .TRANSLATION; result.position = .{ v.x, v.y, v.z };
            case .ROTATION; result.rotation = .{ v.x, v.y, v.z, v.w };
            case .SCALE; result.scale = .{ v.x, v.y, v.z };
        }
    }

    return result;
}

// Blends two poses into `out` (which may be `a` or `b`): positions and scales by lerp, rotations
// by nlerp. `t` = 0 gives `a`, 1 gives `b`.
//
// ```jai
// a := Transform.[.{ position = Vec3.{ 0, 0, 0 } }];
// b := Transform.[.{ position = Vec3.{ 2, 0, 0 } }];
// out: [1] Transform;
// blend_poses(out, a, b, 0.25);
// assert(out[0].position.x == 0.5);
// ```
blend_poses :: (out: [] Transform, a: [] Transform, b: [] Transform, t: float) {
    for 0..out.count - 1 out[it] = lerp_transform(a[it], b[it], t);
}

// `blend_poses` where each joint's weight is `t` times the mask's weight for it.
blend_poses_masked :: (out: [] Transform, a: [] Transform, b: [] Transform, t: float, mask: *Joint_Mask) {
    for 0..out.count - 1 {
        w := t;
        if mask && it < mask.weights.count w *= mask.weights[it];
        out[it] = lerp_transform(a[it], b[it], w);
    }
}

// The difference of `pose` from `reference`, to apply on top of other poses later: translation
// and scale differences, and the rotation that turns the reference into the pose.
//
// ```jai
// reference := Transform.[.{ position = Vec3.{ 1, 0, 0 } }];
// pose := Transform.[.{ position = Vec3.{ 3, 0, 0 } }];
// delta: [1] Transform;
// make_additive(delta, pose, reference);
// assert(delta[0].position.x == 2);
// ```
make_additive :: (delta: [] Transform, pose: [] Transform, reference: [] Transform) {
    for 0..delta.count - 1 {
        delta[it].position = pose[it].position - reference[it].position;
        delta[it].rotation = normalize_or(pose[it].rotation * conjugate(reference[it].rotation), Quat.IDENTITY);
        delta[it].scale = pose[it].scale - reference[it].scale;
    }
}

// Applies an additive `delta` on top of `base` with `weight` (times the mask's, if any).
//
// ```jai
// base := Transform.[.{ position = Vec3.{ 1, 0, 0 } }];
// delta := Transform.[.{ position = Vec3.{ 2, 0, 0 } }];
// apply_additive(base, delta, 0.5, null);
// assert(base[0].position.x == 2);
// ```
apply_additive :: (base: [] Transform, delta: [] Transform, weight: float, mask: *Joint_Mask) {
    for 0..base.count - 1 {
        w := weight;
        if mask && it < mask.weights.count w *= mask.weights[it];
        if w == 0 continue;

        base[it].position += delta[it].position * w;
        base[it].rotation = normalize_or(nlerp(Quat.IDENTITY, delta[it].rotation, w) * base[it].rotation, Quat.IDENTITY);
        base[it].scale += delta[it].scale * w;
    }
}
