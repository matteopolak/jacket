#import "Basic";
#import "Extensions/Linear";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

// A pose and its skeleton-space transforms for the demo arm.
IK_Rig :: struct {
    skeleton: Skeleton;
    pose: [..] Transform;
    model: [..] Transform;
}

ik_rig :: () -> IK_Rig {
    rig: IK_Rig;
    rig.skeleton = make_demo_arm();
    array_resize(*rig.pose, 3);
    array_resize(*rig.model, 3);
    bind_pose(*rig.skeleton, rig.pose);
    update_model_transforms(*rig.skeleton, rig.pose, rig.model);

    return rig;
}

ik_free :: (rig: *IK_Rig) {
    release_asset(*rig.skeleton);
    array_free(rig.pose);
    array_free(rig.model);
}

two_bone_reaches_targets :: (t: *Test) {
    for target: Vec3.[Vec3.{ 0.5, 1, 0.5 }, Vec3.{ 1.5, 0.5, 0 }, Vec3.{ -1, 1.2, 0.7 }, Vec3.{ 0, 0.3, 1.1 }, Vec3.{ 0.2, 1.9, 0 }] {
        rig := ik_rig();

        defer ik_free(*rig);

        c := IK_Constraint.{ root = 0, mid = 1, tip = 2, target = target };

        assert(solve_two_bone(*rig.skeleton, rig.pose, rig.model, *c));
        assert(c.reached);
        assert(length(rig.model[2].position - target) < 0.001);

        // The limb keeps its bone lengths.
        assert(approx_equal(length(rig.model[1].position - rig.model[0].position), 1, 0.001));
        assert(approx_equal(length(rig.model[2].position - rig.model[1].position), 1, 0.001));
    }
} @test

two_bone_clamps_unreachable_targets :: (t: *Test) {
    rig := ik_rig();

    defer ik_free(*rig);

    target := Vec3.{ 3, 4, 0 }; // 5 away; the arm is 2 long
    c := IK_Constraint.{ root = 0, mid = 1, tip = 2, target = target };

    assert(!solve_two_bone(*rig.skeleton, rig.pose, rig.model, *c));
    assert(!c.reached);

    tip := rig.model[2].position;

    assert(approx_equal(length(tip), 2, 0.01)); // fully stretched
    assert(approx_equal(normalize_or_zero(tip), normalize_or_zero(target), 0.001)); // pointing at the target
} @test

two_bone_pole_picks_the_bend_side :: (t: *Test) {
    target := Vec3.{ 1, 1, 0 };

    toward := ik_rig();

    defer ik_free(*toward);
    c := IK_Constraint.{ root = 0, mid = 1, tip = 2, target = target, pole = Vec3.{ 0, 0, 5 }, use_pole = true };

    assert(solve_two_bone(*toward.skeleton, toward.pose, toward.model, *c));
    assert(toward.model[1].position.z > 0.1);

    away := ik_rig();

    defer ik_free(*away);
    c = .{ root = 0, mid = 1, tip = 2, target = target, pole = Vec3.{ 0, 0, -5 }, use_pole = true };
    assert(solve_two_bone(*away.skeleton, away.pose, away.model, *c));
    assert(away.model[1].position.z < -0.1);
    assert(length(away.model[2].position - target) < 0.001);
} @test

two_bone_weight_blends :: (t: *Test) {
    target := Vec3.{ 1, 1, 0.5 };

    full := ik_rig();

    defer ik_free(*full);
    half := ik_rig();

    defer ik_free(*half);
    none := ik_rig();

    defer ik_free(*none);

    c := IK_Constraint.{ root = 0, mid = 1, tip = 2, target = target };

    solve_two_bone(*full.skeleton, full.pose, full.model, *c);
    c.weight = 0.5;
    solve_two_bone(*half.skeleton, half.pose, half.model, *c);
    c.weight = 0;
    solve_two_bone(*none.skeleton, none.pose, none.model, *c);

    bound := Vec3.{ 0, 2, 0 };
    d_full := length(full.model[2].position - bound);
    d_half := length(half.model[2].position - bound);

    assert(d_half > 0.05 && d_half < d_full);
    assert(length(none.model[2].position - bound) < 0.001);
} @test

// A straight chain of `n` joints, 0.5 apart going up.
ik_chain :: (n: s64) -> Skeleton {
    s: Skeleton;
    parent: s32 = -1;

    for 0..n - 1 parent = add_joint(*s, tprint("j%", it), parent, .{ position = ifx it == 0 then Vec3.{ 0, 0, 0 } else Vec3.{ 0, 0.5, 0 } });

    finalize_skeleton(*s);

    return s;
}

fabrik_converges :: (t: *Test) {
    skeleton := ik_chain(6);

    defer release_asset(*skeleton);
    pose := NewArray(6, Transform);
    model := NewArray(6, Transform);

    defer {
        array_free(pose);
        array_free(model);
    }

    bind_pose(*skeleton, pose);
    update_model_transforms(*skeleton, pose, model);

    target := Vec3.{ 1.2, 0.8, 0.6 };
    c := IK_Constraint.{ kind = .FABRIK, tip = 5, chain_length = 6, target = target, iterations = 32, tolerance = 0.001 };
    sweeps := solve_fabrik(*skeleton, pose, model, *c);

    assert(c.reached && sweeps > 0 && sweeps <= 32);
    assert(length(model[5].position - target) < 0.002);
    for 1..5 assert(approx_equal(length(model[it].position - model[it - 1].position), 0.5, 0.001));

    assert(model[0].position == Vec3.{ 0, 0, 0 }); // the base stays put

    // Already at the target: no sweeps needed.
    c.target = model[5].position;
    assert(solve_fabrik(*skeleton, pose, model, *c) == 0 && c.reached);
} @test

fabrik_stretches_toward_unreachable_targets :: (t: *Test) {
    skeleton := ik_chain(4);

    defer release_asset(*skeleton);
    pose := NewArray(4, Transform);
    model := NewArray(4, Transform);

    defer {
        array_free(pose);
        array_free(model);
    }

    bind_pose(*skeleton, pose);
    update_model_transforms(*skeleton, pose, model);

    target := Vec3.{ 0, 0, 10 };
    c := IK_Constraint.{ kind = .FABRIK, tip = 3, chain_length = 4, target = target };

    solve_fabrik(*skeleton, pose, model, *c);

    assert(!c.reached);
    assert(approx_equal(model[3].position, Vec3.{ 0, 0, 1.5 }, 0.01));
} @test

fabrik_partial_chain_leaves_the_rest :: (t: *Test) {
    skeleton := ik_chain(6);

    defer release_asset(*skeleton);
    pose := NewArray(6, Transform);
    model := NewArray(6, Transform);

    defer {
        array_free(pose);
        array_free(model);
    }

    bind_pose(*skeleton, pose);
    update_model_transforms(*skeleton, pose, model);

    // Only the last three joints (3, 4, 5) are the chain: joint 3 is its base.
    c := IK_Constraint.{ kind = .FABRIK, tip = 5, chain_length = 3, target = Vec3.{ 0.5, 1.8, 0.4 }, iterations = 32 };

    solve_fabrik(*skeleton, pose, model, *c);

    assert(c.reached);
    assert(approx_equal(model[3].position, Vec3.{ 0, 1.5, 0 }, 0.001));
    assert(pose[0].rotation == Quat.{} && pose[1].rotation == Quat.{});
} @test

ik_game :: () -> *Game {
    game := create_game(.{ window = false, threads = 0 });
    enable_animation(game);
    return game;
}

animator_applies_ik_before_skinning :: (t: *Test) {
    game := ik_game();

    defer destroy_game(game);
    lib := animation_library(game);

    skeleton := add_skeleton(lib, make_demo_humanoid());
    graph := add_graph(lib, make_single_clip_graph(add_clip(lib, make_demo_walk_clip())));
    e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = graph });

    arm := add_two_bone_ik(game, e, "l_arm", "l_forearm", "l_hand");
    chain := add_fabrik_ik(game, e, "r_hand", 3);

    assert(arm == 0 && chain == 1);
    assert(add_two_bone_ik(game, e, "l_arm", "nope", "l_hand") == -1);

    arm_target := Vec3.{ -0.35, 1.3, -0.2 };
    chain_target := Vec3.{ 0.4, 1.4, -0.2 };

    assert(set_ik_target(game, e, arm, arm_target));
    assert(set_ik_pole(game, e, arm, Vec3.{ -1, 1, 3 }));
    assert(set_ik_target(game, e, chain, chain_target));

    tick(game, 1.0 / 30);

    hand := find_joint(get(*lib.assets.skeletons, skeleton), "l_hand");
    r_hand := find_joint(get(*lib.assets.skeletons, skeleton), "r_hand");
    model := joint_matrices(game, e);
    hand_position := Vec3.{ model[hand].cols[3].x, model[hand].cols[3].y, model[hand].cols[3].z };
    r_position := Vec3.{ model[r_hand].cols[3].x, model[r_hand].cols[3].y, model[r_hand].cols[3].z };

    assert(ik_reached(game, e, arm) && ik_reached(game, e, chain));
    assert(length(hand_position - arm_target) < 0.002);
    assert(length(r_position - chain_target) < 0.003);
    assert(lib.stats.ik_solves == 2);

    // Disabling the weight returns the animated pose.
    set_ik_target(game, e, arm, arm_target, 0);
    tick(game, 1.0 / 30);
    model = joint_matrices(game, e);
    hand_position = Vec3.{ model[hand].cols[3].x, model[hand].cols[3].y, model[hand].cols[3].z };
    assert(length(hand_position - arm_target) > 0.05);
} @test

// The skinned position of a point rigidly attached to `joint`, computed from transforms only.
reference_skin :: (skeleton: *Skeleton, pose: [] Transform, joint: s64, bind_point: Vec3) -> Vec3 {
    bind_world: [..] Transform;
    pose_world: [..] Transform;

    bind_world.allocator = temp;
    pose_world.allocator = temp;

    for 0..pose.count - 1 {
        parent := skeleton.parents[it];
        array_add(*bind_world, ifx parent >= 0 then compose(bind_world[parent], skeleton.bind[it]) else skeleton.bind[it]);
        array_add(*pose_world, ifx parent >= 0 then compose(pose_world[parent], pose[it]) else pose[it]);
    }

    local_point := transform_point(inverse(bind_world[joint]), bind_point);

    return transform_point(pose_world[joint], local_point);
}

skinning_with_bind_pose_reproduces_the_mesh :: (t: *Test) {
    game := ik_game();

    defer destroy_game(game);
    lib := animation_library(game);

    // An empty graph pose is the bind pose.
    skeleton_handle := add_skeleton(lib, make_demo_humanoid());
    empty: Animation_Clip;
    graph := add_graph(lib, make_single_clip_graph(add_clip(lib, empty)));
    e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton_handle, graph = graph });

    tick(game, 1.0 / 60);

    palette := skin_palette(game, e);

    assert(palette.count == 17);

    // Vertices scattered around, each tied to one or two joints.
    rng := Prng.{ state = 99 };
    vertices: [..] Vertex;
    skin: [..] Skin_Vertex;

    defer {
        array_free(vertices);
        array_free(skin);
    }

    for 0..199 {
        p := Vec3.{ next_range(*rng, -1, 1), next_range(*rng, 0, 2), next_range(*rng, -1, 1) };
        n := normalize(Vec3.{ next_range(*rng, -1, 1), next_range(*rng, -1, 1), next_range(*rng, -1, 1) });
        j0 := cast(u16) next_int(*rng, 0, 16);
        j1 := cast(u16) next_int(*rng, 0, 16);
        w := next_float(*rng);

        array_add(*vertices, .{ position = p, normal = n });
        array_add(*skin, .{ joints = .[j0, j1, 0, 0], weights = .{ w, 1 - w, 0, 0 } });
    }

    positions := NewArray(vertices.count, Vec3);
    normals := NewArray(vertices.count, Vec3);

    defer {
        array_free(positions);
        array_free(normals);
    }

    skin_vertices(vertices, skin, palette, positions, normals);

    for vertices {
        assert(approx_equal(positions[it_index], it.position, 0.0005));
        assert(approx_equal(normals[it_index], it.normal, 0.0005));
    }
} @test

skinning_follows_the_animated_pose :: (t: *Test) {
    game := ik_game();

    defer destroy_game(game);
    lib := animation_library(game);

    skeleton_handle := add_skeleton(lib, make_demo_arm());
    graph := add_graph(lib, make_single_clip_graph(add_clip(lib, make_demo_arm_clip())));
    e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton_handle, graph = graph });

    tick(game, 0.5); // the elbow is fully bent
    pose := current_pose(game, e);

    assert(abs(pose[1].rotation.z - quat_axis_angle(Vec3.{ 0, 0, 1 }, 1.2).z) < 0.01);

    skeleton := get(*lib.assets.skeletons, skeleton_handle);
    palette := skin_palette(game, e);

    // Points near each joint, skinned 100% to it or shared between two.
    points := Vec3.[Vec3.{ 0, 0.5, 0 }, Vec3.{ 0.1, 1, 0 }, Vec3.{ 0, 1.7, 0.2 }, Vec3.{ -0.2, 2, 0 }];
    joints := u16.[0, 1, 2, 2];

    vertices: [..] Vertex;
    skin: [..] Skin_Vertex;

    defer {
        array_free(vertices);
        array_free(skin);
    }

    for points {
        array_add(*vertices, .{ position = it, normal = Vec3.{ 0, 1, 0 } });
        array_add(*skin, .{ joints = .[joints[it_index], 0, 0, 0], weights = .{ 1, 0, 0, 0 } });
    }

    positions := NewArray(4, Vec3);
    normals := NewArray(4, Vec3);

    defer {
        array_free(positions);
        array_free(normals);
    }

    skin_vertices(vertices, skin, palette, positions, normals);

    for points {
        expected := reference_skin(skeleton, pose, joints[it_index], it);
        assert(approx_equal(positions[it_index], expected, 0.001));
    }

    // The hand moved: skinning actually changed something.
    assert(length(positions[3] - points[3]) > 0.5);

    // Normals rotate with their joint and stay unit length.
    for normals assert(approx_equal(length(it), 1, 0.001));
} @test

palette_uploads_column_major :: (t: *Test) {
    palette := Mat4.[Mat4.IDENTITY, transform_matrix(.{ position = Vec3.{ 1, 2, 3 }, rotation = quat_axis_angle(Vec3.{ 0, 0, 1 }, 0.5) })];
    out := NewArray(32, float);

    defer array_free(out);
    write_palette_gpu(out, palette);

    // Column 3 (elements 12..14) is the translation.
    assert(out[0] == 1 && out[5] == 1 && out[10] == 1 && out[15] == 1);
    assert(out[16 + 12] == 1 && out[16 + 13] == 2 && out[16 + 14] == 3 && out[16 + 15] == 1);
    // Column-major: the first column is the rotated x axis.
    assert(approx_equal(out[16], dcos(0.5), 0.001) && approx_equal(out[17], dsin(0.5), 0.001));
} @test
