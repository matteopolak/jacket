// Animation data: skeletons, clips and the poses sampled from them.
//
// A `Skeleton` is a list of joints in parent-before-child order, each with a bind pose. An
// `Animation_Clip` holds keyed channels (one per joint and property) that drive joint-local
// transforms. A pose is a plain `[] Transform`, one local transform per joint, in skeleton order.

Skeleton_Handle :: Handle(Skeleton);
Clip_Handle :: Handle(Animation_Clip);

// A joint hierarchy. Joints are stored parent before child, so world transforms are one forward
// pass.
Skeleton :: struct {
    names: [..] string; // interned
    parents: [..] s32; // -1 for a root; always less than the joint's own index
    bind: [..] Transform; // local bind pose
    inverse_bind: [..] Mat4; // inverse of the bind pose in skeleton space, for skinning
}

// What a channel animates.
Channel_Kind :: enum u8 {
    TRANSLATION;
    ROTATION;
    SCALE;
}

// How a channel moves between keys.
Interpolation :: enum u8 {
    STEP; // hold each key until the next
    LINEAR; // lerp (nlerp for rotations)
    CUBIC; // cubic Hermite with an in and an out tangent per key (glTF CUBICSPLINE)
}

// The keys of one property of one joint. `times` and `values` of the clip hold the data: key `k`
// is at `times[first_key + k]`; its value is `values[first_value + k]` (cubic channels hold three
// values per key: in tangent, value, out tangent). Translations and scales use `xyz`, rotations
// all four lanes.
Clip_Channel :: struct {
    joint: s32;
    kind: Channel_Kind;
    interpolation: Interpolation;
    key_count: s32;
    first_key: s32;
    first_value: s32;

    // Compressed clips quantize translations and scales into this box.
    range_min: Vec3;
    range_extent: Vec3;
}

// Keyed motion for the joints of a skeleton. Channels may be compressed with `compress_clip`,
// which swaps the float keys for 16-bit ones; sampling works the same either way.
Animation_Clip :: struct {
    duration: float; // seconds
    looping := true;
    channels: [..] Clip_Channel;
    times: [..] float;
    values: [..] Vec4;

    // Filled instead of `times` and `values` when `compressed`: times as a fraction of the
    // duration, values as three u16 per key.
    packed_times: [..] u16;
    packed_values: [..] u16;
    compressed: bool;
}

// Frees what a skeleton owns. Called by `remove_asset` and when the library closes.
release_asset :: (skeleton: *Skeleton) {
    array_free(skeleton.names);
    array_free(skeleton.parents);
    array_free(skeleton.bind);
    array_free(skeleton.inverse_bind);
    skeleton.* = .{};
}

// Frees what a clip owns.
release_asset :: (clip: *Animation_Clip) {
    array_free(clip.channels);
    array_free(clip.times);
    array_free(clip.values);
    array_free(clip.packed_times);
    array_free(clip.packed_values);
    clip.* = .{};
}

// How many joints a skeleton has.
joint_count :: inline (skeleton: *Skeleton) -> s64 {
    return skeleton.parents.count;
}

// Adds a joint under `parent` (-1 for a root) with a local bind transform. The parent must
// already exist. Returns the joint's index. Call `finalize_skeleton` when all joints are in.
//
// ```jai
// s: Skeleton;
// defer release_asset(*s);
// root := add_joint(*s, "root", -1, .{});
// arm := add_joint(*s, "arm", root, .{ position = Vec3.{ 0, 1, 0 } });
// finalize_skeleton(*s);
// assert(arm == 1 && s.parents[arm] == root);
// assert(approx_equal(s.inverse_bind[arm].cols[3].y, -1, 0.0001));
// ```
add_joint :: (skeleton: *Skeleton, name: string, parent: s32, local: Transform) -> s32 {
    assert(parent < cast(s32) skeleton.parents.count, "a joint's parent must come before it");

    array_add(*skeleton.names, intern(name));
    array_add(*skeleton.parents, parent);
    array_add(*skeleton.bind, local);
    array_add(*skeleton.inverse_bind, Mat4.IDENTITY);

    return cast(s32) (skeleton.parents.count - 1);
}

// Computes the inverse bind matrices from the bind pose. Skip this when they come from a file.
finalize_skeleton :: (skeleton: *Skeleton) {
    world: [..] Mat4;
    world.allocator = temp;
    array_resize(*world, skeleton.parents.count);

    for skeleton.bind {
        local := transform_matrix(it);
        parent := skeleton.parents[it_index];
        world[it_index] = ifx parent >= 0 then world[parent] * local else local;
        skeleton.inverse_bind[it_index] = inverse_affine(world[it_index]);
    }
}

// The index of the joint with this name, or -1.
find_joint :: (skeleton: *Skeleton, name: string) -> s32 {
    for skeleton.names if it == name return cast(s32) it_index;
    return -1;
}

// Whether every parent comes before its child and every array has one entry per joint.
validate_skeleton :: (skeleton: *Skeleton) -> bool {
    n := skeleton.parents.count;
    if skeleton.names.count != n || skeleton.bind.count != n || skeleton.inverse_bind.count != n return false;

    for skeleton.parents if it >= cast(s32) it_index return false;
    return true;
}

// Copies the bind pose into `pose`.
bind_pose :: (skeleton: *Skeleton, pose: [] Transform) {
    n := min(pose.count, skeleton.bind.count);
    memcpy(pose.data, skeleton.bind.data, n * size_of(Transform));
}

// The inverse of an affine matrix (rotation, scale and translation; shear is handled too), or the
// identity when it has none.
inverse_affine :: (m: Mat4) -> Mat4 {
    inv, ok := inverse(convert(Affine3, m));
    if !ok return Mat4.IDENTITY;
    return convert(Mat4, inv);
}

// Adds a channel of keys to a clip and extends its duration to the last key. `values` has one
// entry per key (three per key for cubic: in tangent, value, out tangent). Returns the channel
// index.
//
// ```jai
// clip: Animation_Clip;
// defer release_asset(*clip);
// add_channel(*clip, 0, .TRANSLATION, .LINEAR, .[0, 1], .[.{ 0, 0, 0, 0 }, .{ 2, 0, 0, 0 }]);
// assert(clip.duration == 1 && clip.channels.count == 1);
// ```
add_channel :: (clip: *Animation_Clip, joint: s32, kind: Channel_Kind, interpolation: Interpolation, times: [] float, values: [] Vec4) -> s32 {
    stride := ifx interpolation == .CUBIC then 3 else 1;

    assert(times.count > 0 && values.count == times.count * stride, "a channel needs one value per key");
    assert(!clip.compressed, "cannot add keys to a compressed clip");

    channel: Clip_Channel;
    channel.joint = joint;
    channel.kind = kind;
    channel.interpolation = interpolation;
    channel.key_count = cast(s32) times.count;
    channel.first_key = cast(s32) clip.times.count;
    channel.first_value = cast(s32) clip.values.count;

    for times array_add(*clip.times, it);
    for values array_add(*clip.values, it);

    array_add(*clip.channels, channel);

    clip.duration = max(clip.duration, times[times.count - 1]);

    return cast(s32) (clip.channels.count - 1);
}

// `add_channel` for translations.
add_translation_channel :: (clip: *Animation_Clip, joint: s32, times: [] float, positions: [] Vec3, interpolation := Interpolation.LINEAR) -> s32 {
    values: [..] Vec4;
    values.allocator = temp;
    for positions array_add(*values, .{ it.x, it.y, it.z, 0 });

    return add_channel(clip, joint, .TRANSLATION, interpolation, times, values);
}

// `add_channel` for rotations.
add_rotation_channel :: (clip: *Animation_Clip, joint: s32, times: [] float, rotations: [] Quat, interpolation := Interpolation.LINEAR) -> s32 {
    values: [..] Vec4;
    values.allocator = temp;
    for rotations array_add(*values, .{ it.x, it.y, it.z, it.w });

    return add_channel(clip, joint, .ROTATION, interpolation, times, values);
}

// `add_channel` for scales.
add_scale_channel :: (clip: *Animation_Clip, joint: s32, times: [] float, scales: [] Vec3, interpolation := Interpolation.LINEAR) -> s32 {
    values: [..] Vec4;
    values.allocator = temp;
    for scales array_add(*values, .{ it.x, it.y, it.z, 0 });

    return add_channel(clip, joint, .SCALE, interpolation, times, values);
}

// How many keys a clip holds over all its channels.
key_count :: (clip: *Animation_Clip) -> s64 {
    total: s64;
    for clip.channels total += it.key_count;
    return total;
}

// The bytes a clip's key data takes (what compression shrinks): times and values.
//
// ```jai
// clip: Animation_Clip;
// defer release_asset(*clip);
// add_channel(*clip, 0, .SCALE, .LINEAR, .[0, 1], .[.{ 1, 1, 1, 0 }, .{ 2, 2, 2, 0 }]);
// assert(data_bytes(*clip) == 2 * 4 + 2 * 16);
// ```
data_bytes :: (clip: *Animation_Clip) -> s64 {
    return clip.times.count * size_of(float) + clip.values.count * size_of(Vec4)
         + clip.packed_times.count * size_of(u16) + clip.packed_values.count * size_of(u16);
}

// Per-joint weights in [0, 1] that limit where a layer or additive pose applies.
Joint_Mask :: struct {
    weights: [..] float;
}

// A mask that gives `weight` to the joint `root` and, if `descendants`, everything under it, and 0
// to the rest. Returns false (and an all-zero mask) if there is no such joint.
//
// ```jai
// skeleton := make_demo_arm();
// defer release_asset(*skeleton);
// mask: Joint_Mask;
// defer array_free(mask.weights);
// assert(make_joint_mask(*mask, *skeleton, "elbow"));
// assert(mask.weights[0] == 0 && mask.weights[1] == 1 && mask.weights[2] == 1);
// ```
make_joint_mask :: (mask: *Joint_Mask, skeleton: *Skeleton, root: string, descendants := true, weight: float = 1) -> bool {
    array_resize(*mask.weights, skeleton.parents.count);
    for *mask.weights it.* = 0;

    index := find_joint(skeleton, root);
    if index < 0 return false;

    mask.weights[index] = weight;

    if descendants {
        for index + 1..skeleton.parents.count - 1 {
            parent := skeleton.parents[it];
            if parent >= index && mask.weights[parent] != 0 mask.weights[it] = weight;
        }
    }

    return true;
}

// Frees a mask.
release_mask :: (mask: *Joint_Mask) {
    array_free(mask.weights);
}
