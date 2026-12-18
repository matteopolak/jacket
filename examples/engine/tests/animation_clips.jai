#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

// A three-joint arm and a clip with a translation, a rotation and a scale channel.
clips_arm_clip :: () -> Animation_Clip {
    clip: Animation_Clip;

    add_translation_channel(*clip, 0, .[0, 1, 2], .[Vec3.{ 0, 0, 0 }, Vec3.{ 2, 0, 0 }, Vec3.{ 2, 4, 0 }]);
    add_rotation_channel(*clip, 1, .[0, 2], .[Quat.{}, quat_axis_angle(Vec3.{ 0, 0, 1 }, 1)]);
    add_scale_channel(*clip, 2, .[0, 1], .[Vec3.{ 1, 1, 1 }, Vec3.{ 3, 3, 3 }], .STEP);

    return clip;
}

sampling_at_and_between_keys :: (t: *Test) {
    skeleton := make_demo_arm();

    defer release_asset(*skeleton);
    clip := clips_arm_clip();

    defer release_asset(*clip);
    clip.looping = false;

    pose := NewArray(3, Transform);

    defer array_free(pose);

    sample_clip(*skeleton, *clip, 0, pose);
    assert(pose[0].position == Vec3.{ 0, 0, 0 });
    assert(approx_equal(pose[1].rotation.w, 1, 0.0001));

    sample_clip(*skeleton, *clip, 1, pose);
    assert(pose[0].position == Vec3.{ 2, 0, 0 });

    sample_clip(*skeleton, *clip, 0.5, pose);
    assert(pose[0].position == Vec3.{ 1, 0, 0 });
    assert(pose[2].scale == Vec3.{ 1, 1, 1 }); // step: holds the first key

    sample_clip(*skeleton, *clip, 1.5, pose);
    assert(pose[0].position == Vec3.{ 2, 2, 0 });
    expected := quat_axis_angle(Vec3.{ 0, 0, 1 }, 0.75);

    assert(abs(pose[1].rotation.z - expected.z) < 0.01);
    assert(pose[2].scale == Vec3.{ 3, 3, 3 });

    // Past the end a clip that does not loop holds its last key.
    sample_clip(*skeleton, *clip, 10, pose);
    assert(pose[0].position == Vec3.{ 2, 4, 0 });
} @test

looping_wraps_time :: (t: *Test) {
    skeleton := make_demo_arm();

    defer release_asset(*skeleton);
    clip := clips_arm_clip();

    defer release_asset(*clip);
    assert(clip.looping);

    a := NewArray(3, Transform);
    b := NewArray(3, Transform);

    defer {
        array_free(a);
        array_free(b);
    }

    sample_clip(*skeleton, *clip, 0.5, a);
    sample_clip(*skeleton, *clip, 0.5 + 2 * 3, b);
    assert(approx_equal(a[0].position, b[0].position, 0.0001));
    sample_clip(*skeleton, *clip, 0.5 - 2, b);
    assert(approx_equal(a[0].position, b[0].position, 0.0001));
} @test

cubic_channel_hits_keys :: (t: *Test) {
    clip: Animation_Clip;

    defer release_asset(*clip);
    // Two keys, zero tangents: a smoothstep from 0 to 1 in x.
    add_channel(*clip, 0, .TRANSLATION, .CUBIC, .[0, 1], .[.{}, .{ 0, 0, 0, 0 }, .{}, .{}, .{ 1, 0, 0, 0 }, .{}]);
    c := *clip.channels[0];

    assert(sample_channel(*clip, c, 0).x == 0);
    assert(sample_channel(*clip, c, 1).x == 1);
    assert(approx_equal(sample_channel(*clip, c, 0.5).x, 0.5, 0.0001));
    assert(approx_equal(sample_channel(*clip, c, 0.25).x, 0.15625, 0.0001));
} @test

compression_is_smaller_and_close :: (t: *Test) {
    clip := make_demo_walk_clip();

    defer release_asset(*clip);

    // Oversample the clip so there are keys to drop.
    dense: Animation_Clip;

    defer release_asset(*dense);
    dense.duration = clip.duration;
    pose := NewArray(17, Transform);

    defer array_free(pose);
    skeleton := make_demo_humanoid();

    defer release_asset(*skeleton);

    STEPS :: 120;

    for ch: clip.channels {
        channel_index := it_index;
        times: [..] float;
        values: [..] Vec4;

        times.allocator = temp;
        values.allocator = temp;

        for k: 0..STEPS {
            time := clip.duration * cast(float) k / STEPS;
            array_add(*times, time);
            array_add(*values, sample_channel(*clip, *clip.channels[channel_index], time));
        }

        add_channel(*dense, ch.joint, ch.kind, .LINEAR, times, values);
    }

    small, report := compress_clip(*dense);

    defer release_asset(*small);
    assert(small.compressed);
    assert(report.bytes_after * 4 < report.bytes_before);
    assert(report.keys_after < report.keys_before);
    assert(data_bytes(*small) == report.bytes_after);

    // Sampling the compressed clip stays close to the original everywhere.
    worst_position := 0.0;
    worst_rotation := 0.0;
    a := NewArray(17, Transform);
    b := NewArray(17, Transform);

    defer {
        array_free(a);
        array_free(b);
    }

    for 0..199 {
        time := dense.duration * cast(float) it / 200;

        sample_clip(*skeleton, *dense, time, a);
        sample_clip(*skeleton, *small, time, b);

        for j: 0..16 {
            worst_position = max(worst_position, length(a[j].position - b[j].position));
            d := abs(a[j].rotation.x * b[j].rotation.x + a[j].rotation.y * b[j].rotation.y + a[j].rotation.z * b[j].rotation.z + a[j].rotation.w * b[j].rotation.w);
            worst_rotation = max(worst_rotation, 1 - d);
        }
    }

    assert(worst_position < 0.003);
    assert(worst_rotation < 0.0005);

    back := decompress_clip(*small);

    defer release_asset(*back);
    assert(!back.compressed && back.channels.count == dense.channels.count);
} @test

compression_without_reduction_keeps_keys :: (t: *Test) {
    clip := make_demo_walk_clip();

    defer release_asset(*clip);
    small, report := compress_clip(*clip, .{ reduce_keys = false });

    defer release_asset(*small);
    assert(report.keys_after == report.keys_before);
    assert(report.bytes_after < report.bytes_before);
} @test

blending_poses :: (t: *Test) {
    a := Transform.[.{ position = Vec3.{ 0, 0, 0 } }, .{ position = Vec3.{ 0, 0, 0 } }];
    b := Transform.[.{ position = Vec3.{ 2, 0, 0 }, rotation = quat_axis_angle(Vec3.{ 0, 0, 1 }, 1) }, .{ position = Vec3.{ 2, 0, 0 } }];
    out: [2] Transform;

    blend_poses(out, a, b, 0.5);
    assert(out[0].position.x == 1 && out[1].position.x == 1);
    assert(abs(out[0].rotation.z - quat_axis_angle(Vec3.{ 0, 0, 1 }, 0.5).z) < 0.01);

    mask: Joint_Mask;

    defer release_mask(*mask);
    array_add(*mask.weights, 1);
    array_add(*mask.weights, 0);
    blend_poses_masked(out, a, b, 1, *mask);
    assert(out[0].position.x == 2 && out[1].position.x == 0);
} @test

additive_poses :: (t: *Test) {
    reference := Transform.[.{ position = Vec3.{ 1, 0, 0 }, rotation = quat_axis_angle(Vec3.{ 0, 1, 0 }, 0.5) }];
    pose := Transform.[.{ position = Vec3.{ 3, 0, 0 }, rotation = quat_axis_angle(Vec3.{ 0, 1, 0 }, 1.5) }];
    delta: [1] Transform;

    make_additive(delta, pose, reference);
    assert(delta[0].position.x == 2);

    // Applying the full difference on the reference gives the pose back.
    base := reference;

    apply_additive(base, delta, 1, null);
    assert(approx_equal(base[0].position, pose[0].position, 0.0001));
    assert(abs(base[0].rotation.y - pose[0].rotation.y) < 0.001);

    // Half weight: half way.
    base = reference;
    apply_additive(base, delta, 0.5, null);
    assert(approx_equal(base[0].position.x, 2, 0.0001));

    // Zero weight changes nothing.
    base = reference;
    apply_additive(base, delta, 0, null);
    assert(base[0].position.x == 1);
} @test

joint_masks_cover_subtrees :: (t: *Test) {
    skeleton := make_demo_humanoid();

    defer release_asset(*skeleton);
    mask: Joint_Mask;

    defer release_mask(*mask);
    assert(make_joint_mask(*mask, *skeleton, "chest"));
    assert(mask.weights[DEMO_CHEST] == 1 && mask.weights[DEMO_HEAD] == 1 && mask.weights[DEMO_R_ARM + 2] == 1);
    assert(mask.weights[DEMO_HIPS] == 0 && mask.weights[DEMO_L_LEG] == 0);
    assert(!make_joint_mask(*mask, *skeleton, "tail"));
} @test

demo_content_is_valid :: (t: *Test) {
    skeleton := make_demo_humanoid();

    defer release_asset(*skeleton);
    assert(validate_skeleton(*skeleton) && joint_count(*skeleton) == 17);

    pose := NewArray(17, Transform);

    defer array_free(pose);
    walk := make_demo_walk_clip();

    defer release_asset(*walk);
    sample_clip(*skeleton, *walk, 0.3, pose);
    for pose assert(abs(length(it.rotation) * length(it.rotation) - 1) < 0.001);
} @test
