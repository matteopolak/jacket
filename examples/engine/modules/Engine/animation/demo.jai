// Procedural skeletons and clips for samples, tests and the editor's empty scenes.

// Joint indices of `make_demo_humanoid`.
DEMO_ROOT: s32 : 0;
DEMO_HIPS: s32 : 1;
DEMO_SPINE: s32 : 2;
DEMO_CHEST: s32 : 3;
DEMO_HEAD: s32 : 4;
DEMO_L_ARM: s32 : 5; // upper arm; forearm and hand follow
DEMO_R_ARM: s32 : 8;
DEMO_L_LEG: s32 : 11; // thigh; shin and foot follow
DEMO_R_LEG: s32 : 14;

// A three-joint arm hanging up the y axis: shoulder at the origin, elbow one unit up, hand one
// unit above that. Free it with `release_asset`.
//
// ```jai
// arm := make_demo_arm();
// defer release_asset(*arm);
// assert(joint_count(*arm) == 3 && find_joint(*arm, "elbow") == 1);
// ```
make_demo_arm :: () -> Skeleton {
    skeleton: Skeleton;
    root := add_joint(*skeleton, "shoulder", -1, .{});
    elbow := add_joint(*skeleton, "elbow", root, .{ position = Vec3.{ 0, 1, 0 } });

    add_joint(*skeleton, "hand", elbow, .{ position = Vec3.{ 0, 1, 0 } });
    finalize_skeleton(*skeleton);

    return skeleton;
}

// A one-second looping clip for `make_demo_arm`: the elbow bends and straightens.
make_demo_arm_clip :: () -> Animation_Clip {
    clip: Animation_Clip;
    bent := quat_axis_angle(Vec3.{ 0, 0, 1 }, 1.2);
    add_rotation_channel(*clip, 1, .[0, 0.5, 1], .[Quat.{}, bent, Quat.{}]);

    return clip;
}

// A 17-joint humanoid about 1.8 units tall, standing in bind pose facing -z, feet on y = 0. Joint
// 0 is a root at the feet for root motion. Indices are the `DEMO_` constants.
//
// ```jai
// body := make_demo_humanoid();
// defer release_asset(*body);
// assert(joint_count(*body) == 17 && validate_skeleton(*body));
// assert(find_joint(*body, "head") == DEMO_HEAD);
// ```
make_demo_humanoid :: () -> Skeleton {
    s: Skeleton;
    root := add_joint(*s, "root", -1, .{});
    hips := add_joint(*s, "hips", root, .{ position = Vec3.{ 0, 0.95, 0 } });
    spine := add_joint(*s, "spine", hips, .{ position = Vec3.{ 0, 0.2, 0 } });
    chest := add_joint(*s, "chest", spine, .{ position = Vec3.{ 0, 0.25, 0 } });

    add_joint(*s, "head", chest, .{ position = Vec3.{ 0, 0.35, 0 } });

    add_limb(*s, "l_", chest, Vec3.{ -0.2, 0.2, 0 }, 0.28, 0.25, "arm", "forearm", "hand");
    add_limb(*s, "r_", chest, Vec3.{ 0.2, 0.2, 0 }, 0.28, 0.25, "arm", "forearm", "hand");
    add_limb(*s, "l_", hips, Vec3.{ -0.1, -0.05, 0 }, 0.45, 0.45, "thigh", "shin", "foot");
    add_limb(*s, "r_", hips, Vec3.{ 0.1, -0.05, 0 }, 0.45, 0.45, "thigh", "shin", "foot");

    finalize_skeleton(*s);

    return s;
}

// A looping walk cycle for `make_demo_humanoid`: legs and arms swing in opposition, the hips bob
// twice per cycle and the root joint travels `stride` units along -z per cycle (for root motion).
//
// ```jai
// walk := make_demo_walk_clip(duration = 1, stride = 1.5);
// defer release_asset(*walk);
// assert(walk.duration == 1 && walk.looping);
// ```
make_demo_walk_clip :: (duration: float = 1, stride: float = 1.2, swing: float = 0.5) -> Animation_Clip {
    clip: Animation_Clip;
    STEPS :: 12;
    times: [STEPS + 1] float;

    for 0..STEPS times[it] = duration * cast(float) it / STEPS;

    phase :: (i: s64) -> float {
        return TAU * cast(float) i / STEPS;
    }

    x_axis := Vec3.{ 1, 0, 0 };

    // The root travels; everything else swings.
    root_positions: [STEPS + 1] Vec3;
    hip_positions: [STEPS + 1] Vec3;

    for 0..STEPS {
        root_positions[it] = Vec3.{ 0, 0, -stride * cast(float) it / STEPS };
        hip_positions[it] = Vec3.{ 0, 0.95 + 0.03 * dcos(phase(it) * 2), 0 };
    }

    add_translation_channel(*clip, DEMO_ROOT, times, root_positions);
    add_translation_channel(*clip, DEMO_HIPS, times, hip_positions);

    for side: 0..1 {
        sign := ifx side == 0 then 1.0 else -1.0;
        thigh: [STEPS + 1] Quat;
        shin: [STEPS + 1] Quat;
        arm: [STEPS + 1] Quat;

        for 0..STEPS {
            s, _ := dsincos(phase(it));
            thigh[it] = quat_axis_angle(x_axis, sign * swing * s);
            shin[it] = quat_axis_angle(x_axis, max(0.0, -sign * s) * swing * 1.4);
            arm[it] = quat_axis_angle(x_axis, -sign * swing * 0.6 * s);
        }

        leg_joint: s32 = ifx side == 0 then DEMO_L_LEG else DEMO_R_LEG;
        arm_joint: s32 = ifx side == 0 then DEMO_L_ARM else DEMO_R_ARM;

        add_rotation_channel(*clip, leg_joint, times, thigh);
        add_rotation_channel(*clip, leg_joint + 1, times, shin);
        add_rotation_channel(*clip, arm_joint, times, arm);
    }

    return clip;
}

// A short looping idle for `make_demo_humanoid`: the chest breathes (scale) and the head nods.
make_demo_idle_clip :: (duration: float = 2) -> Animation_Clip {
    clip: Animation_Clip;
    times := float.[0, duration * 0.5, duration];

    add_scale_channel(*clip, DEMO_CHEST, times, .[Vec3.{ 1, 1, 1 }, Vec3.{ 1.02, 1.03, 1.02 }, Vec3.{ 1, 1, 1 }]);
    add_rotation_channel(*clip, DEMO_HEAD, times, .[Quat.{}, quat_axis_angle(Vec3.{ 1, 0, 0 }, 0.05), Quat.{}]);

    return clip;
}

// A one-second wave for `make_demo_humanoid`'s right arm, authored as a full pose: use it as an
// additive layer (its difference from the bind pose is the wave).
make_demo_wave_clip :: () -> Animation_Clip {
    clip: Animation_Clip;
    up := quat_axis_angle(Vec3.{ 0, 0, 1 }, 2.4);
    wave := quat_axis_angle(Vec3.{ 0, 0, 1 }, 2.0);
    times := float.[0, 0.5, 1];

    add_rotation_channel(*clip, DEMO_R_ARM, times, .[up, wave, up]);
    z := Vec3.{ 0, 0, 1 };

    add_rotation_channel(*clip, DEMO_R_ARM + 1, times, .[quat_axis_angle(z, 0.4), quat_axis_angle(z, 0.9), quat_axis_angle(z, 0.4)]);

    return clip;
}

#scope_file

// Adds a three-joint limb that hangs down -y.
add_limb :: (s: *Skeleton, side: string, parent: s32, at: Vec3, upper: float, lower: float, a: string, b: string, c: string) {
    first := add_joint(s, tprint("%%", side, a), parent, .{ position = at });
    second := add_joint(s, tprint("%%", side, b), first, .{ position = Vec3.{ 0, -upper, 0 } });
    add_joint(s, tprint("%%", side, c), second, .{ position = Vec3.{ 0, -lower, 0 } });
}
