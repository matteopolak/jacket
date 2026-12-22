#import "Basic";
#import "Extensions/Linear";
#import "Base64";
Property_Math :: #import "Math";
#import "Extensions/Testing";
#import "Extensions/Gltf";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";

property_game :: () -> *Game {
    game := create_game(.{ window = false, threads = 0 });
    enable_animation(game);
    return game;
}

curve_interpolation_modes :: (t: *Test) {
    curve: Curve;

    defer release_curve(*curve);

    assert(evaluate(*curve, 1) == 0); // an empty curve is zero

    add_key(*curve, 0, 0, .CONSTANT);
    add_key(*curve, 1, 10, .LINEAR);
    add_key(*curve, 2, 20, .BEZIER);
    add_key(*curve, 3, 20);

    assert(evaluate(*curve, 0.5) == 0); // constant holds the key's value
    assert(evaluate(*curve, 1.5) == 15); // linear
    assert(evaluate(*curve, -1) == 0 && evaluate(*curve, 9) == 20); // clamped outside

    // A Bezier with flat tangents is an ease in and out.
    set_key_tangents(*curve, 2, 0, 0);
    curve.keys[3].in_tangent = 0;
    assert(approx_equal(evaluate(*curve, 2.5), 20, 0.0001));
    assert(evaluate(*curve, 2) == 20);

    smooth: Curve;

    defer release_curve(*smooth);
    add_key(*smooth, 0, 0);
    add_key(*smooth, 1, 1);
    smooth.keys[0].interpolation = .BEZIER;
    smooth.keys[0].out_tangent = 0;
    smooth.keys[1].in_tangent = 0;
    assert(approx_equal(evaluate(*smooth, 0.5), 0.5, 0.0001));
    assert(approx_equal(evaluate(*smooth, 0.25), 0.15625, 0.0001));
    assert(approx_equal(evaluate(*smooth, 0.75), 0.84375, 0.0001));
} @test

curve_editing :: (t: *Test) {
    curve: Curve;

    defer release_curve(*curve);

    assert(add_key(*curve, 2, 20) == 0);
    assert(add_key(*curve, 0, 0) == 0); // sorted in front
    assert(add_key(*curve, 1, 10) == 1);
    assert(curve.keys.count == 3 && curve.keys[0].time == 0 && curve.keys[1].time == 1 && curve.keys[2].time == 2);

    // Moving past a neighbour re-sorts.
    i := move_key(*curve, 0, 1.5, -4);

    assert(i == 1 && curve.keys[0].time == 1 && curve.keys[1].value == -4 && curve.keys[2].time == 2);
    i = move_key(*curve, 1, 1.2, 7);
    assert(i == 1 && curve.keys[1].value == 7);

    remove_key(*curve, 0);
    assert(curve.keys.count == 2 && curve.keys[0].value == 7);
    remove_key(*curve, 99); // out of range does nothing
    assert(curve.keys.count == 2);

    b := curve_bounds(*curve);

    assert(b.min_time == 1.2 && b.max_time == 2 && b.min_value == 7 && b.max_value == 20);
    empty: Curve;

    assert(curve_bounds(*empty).max_time == 0);
} @test

curve_bounds_include_bezier_overshoot :: (t: *Test) {
    curve: Curve;

    defer release_curve(*curve);
    add_key(*curve, 0, 0, .BEZIER);
    add_key(*curve, 1, 1);
    curve.keys[0].out_tangent = 6; // overshoots above 1 before settling
    curve.keys[1].in_tangent = 0;

    b := curve_bounds(*curve);

    assert(b.max_value > 1.1);
    assert(b.min_value == 0);

    smooth: Curve;

    defer release_curve(*smooth);
    add_key(*smooth, 0, 0);
    add_key(*smooth, 1, 5);
    add_key(*smooth, 2, 0);
    smooth_curve(*smooth);
    assert(smooth.keys[1].in_tangent == 0 && smooth.keys[1].interpolation == .BEZIER);
    assert(evaluate(*smooth, 1) == 5);
} @test

property_paths_resolve :: (t: *Test) {
    game := property_game();

    defer destroy_game(game);
    spawn_with(*game.world, Transform.{}, Light.{});

    b := resolve_property("Light.intensity");

    assert(b.valid && b.leaf == .FLOAT32);
    b = resolve_property("Transform.position.y");
    assert(b.valid && b.leaf == .FLOAT32 && b.offset == 4);
    b = resolve_property("Light.cast_shadows");
    assert(b.valid && b.leaf == .BOOL);
    b = resolve_property("Transform.rotation.euler.y");
    assert(b.valid && b.leaf == .EULER_YAW);

    assert(!resolve_property("Light.nope").valid);
    assert(!resolve_property("Nothing.x").valid);
    assert(!resolve_property("Light").valid);
    assert(!resolve_property("Transform.position").valid); // a vector is not a number
    assert(!resolve_property("Transform.position.q").valid);
} @test

property_animator_drives_components :: (t: *Test) {
    game := property_game();

    defer destroy_game(game);
    lib := animation_library(game);

    clip: Property_Clip;
    clip.looping = false;
    intensity := add_track(*clip, "Light.intensity");

    add_key(*intensity.curve, 0, 1);
    add_key(*intensity.curve, 2, 5);
    height := add_track(*clip, "Transform.position.y");

    add_key(*height.curve, 0, 0);
    add_key(*height.curve, 1, 4, .CONSTANT);
    add_key(*height.curve, 2, 8);
    yaw := add_track(*clip, "Transform.rotation.euler.y");

    add_key(*yaw.curve, 0, 0);
    add_key(*yaw.curve, 2, 90);
    shadows := add_track(*clip, "Light.cast_shadows");

    add_key(*shadows.curve, 0, 1, .CONSTANT);
    add_key(*shadows.curve, 1, 0);
    red := add_track(*clip, "Light.color.r");

    add_key(*red.curve, 0, 1);
    add_key(*red.curve, 2, 0);
    missing := add_track(*clip, "Light.no_such");

    add_key(*missing.curve, 0, 1);
    update_clip_duration(*clip);
    assert(clip.duration == 2);

    handle := add_property_clip(lib, clip);
    e := spawn_with(*game.world, Transform.{ position = Vec3.{ 7, 0, 7 } }, Light.{ intensity = 1 }, Property_Animator.{ clip = handle });

    tick(game, 1);
    light := get(*game.world, e, Light);

    assert(approx_equal(light.intensity, 3, 0.0001));
    assert(transform(game, e).position.y == 4);
    assert(transform(game, e).position.x == 7 && transform(game, e).position.z == 7);
    assert(!light.cast_shadows);
    assert(approx_equal(light.color.r, 0.5, 0.0001));

    _, yaw_now, _ := quat_to_euler(transform(game, e).rotation);

    assert(approx_equal(yaw_now, PI / 4, 0.001));

    // The clip does not loop: it ends at its last values and stops.
    tick(game, 5);
    light = get(*game.world, e, Light);
    assert(approx_equal(light.intensity, 5, 0.0001) && transform(game, e).position.y == 8);
    assert(!get(*game.world, e, Property_Animator).playing);
    _, yaw_now, _ = quat_to_euler(transform(game, e).rotation);
    assert(approx_equal(yaw_now, PI / 2, 0.001));
    assert(lib.stats.property_values_written > 0);
} @test

property_animator_loops_and_scrubs :: (t: *Test) {
    game := property_game();

    defer destroy_game(game);
    lib := animation_library(game);

    clip: Property_Clip;
    clip.looping = true;
    track := add_track(*clip, "Light.intensity");

    add_key(*track.curve, 0, 0);
    add_key(*track.curve, 1, 10);
    update_clip_duration(*clip);
    handle := add_property_clip(lib, clip);

    e := spawn_with(*game.world, Light.{}, Property_Animator.{ clip = handle, speed = 2 });

    tick(game, 0.25); // time 0.5
    assert(approx_equal(get(*game.world, e, Light).intensity, 5, 0.0001));
    tick(game, 0.5); // time 1.5 wraps to 0.5
    assert(approx_equal(get(*game.world, e, Light).intensity, 5, 0.0001));
    assert(get(*game.world, e, Property_Animator).playing);

    // The editor scrubs by applying the clip at a chosen time.
    written := apply_property_clip(*game.world, e, get(*lib.assets.property_clips, handle), 0.8);

    assert(written == 1 && approx_equal(get(*game.world, e, Light).intensity, 8, 0.0001));

    // An entity without the component is skipped quietly.
    bare := spawn_with(*game.world, Name.{ intern("bare") });

    assert(apply_property_clip(*game.world, bare, get(*lib.assets.property_clips, handle), 0.5) == 0);
} @test

// ---- glTF -----------------------------------------------------------------------------------

push_float :: (bytes: *[..] u8, value: float) {
    v := value;
    p := cast(*u8) *v;
    for 0..3 array_add(bytes, p[it]);
}

// Two joints listed child first under a transformed armature node, animated.
gltf_text :: () -> string {
    bytes: [..] u8;

    defer array_free(bytes);

    for float.[0, 1] push_float(*bytes, it); // 0: times
    for float.[0, 0, 0, 1, 0, 0, sqrt(0.5), sqrt(0.5)] push_float(*bytes, it); // 1: rotations
    for float.[0, 1, 0, 0, 3, 0] push_float(*bytes, it); // 2: translations of the lower joint
    // 3: inverse bind matrices, in skin order: lower (world y 12), then upper (world y 11).
    for y: float.[-12, -11] for float.[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, y, 0, 1] push_float(*bytes, it);
    for float.[0, 1, 0, 0, 2, 0] push_float(*bytes, it); // 4: translations of the upper joint
    for float.[0, 0, 0, 1, 0, 0, 0, 1, 0] push_float(*bytes, it); // 5: a triangle
    for u8.[0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0] array_add(*bytes, it); // 6: its joints (glTF numbers)
    for 0..2 for float.[0.75, 0.25, 0, 0] push_float(*bytes, it); // 7: its weights

    encoded := base64_encode(string.{ bytes.count, bytes.data });

    defer free(encoded.data);

    return tprint(#string JSON
{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,3]}],
"nodes":[{"name":"armature","translation":[0,10,0],"children":[1]},{"name":"upper","translation":[0,1,0],"children":[2]},{"name":"lower","translation":[0,1,0]},{"name":"body","mesh":0,"skin":0}],
"meshes":[{"primitives":[{"attributes":{"POSITION":5,"JOINTS_0":6,"WEIGHTS_0":7}}]}],
"skins":[{"joints":[2,1],"inverseBindMatrices":3}],
"animations":[{"name":"bend","samplers":[{"input":0,"output":1},{"input":0,"output":2},{"input":0,"output":4}],
"channels":[{"sampler":0,"target":{"node":1,"path":"rotation"}},{"sampler":1,"target":{"node":2,"path":"translation"}},{"sampler":2,"target":{"node":1,"path":"translation"}}]}],
"buffers":[{"byteLength":%1,"uri":"data:application/octet-stream;base64,%2"}],
"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":8},{"buffer":0,"byteOffset":8,"byteLength":32},{"buffer":0,"byteOffset":40,"byteLength":24},{"buffer":0,"byteOffset":64,"byteLength":128},{"buffer":0,"byteOffset":192,"byteLength":24},{"buffer":0,"byteOffset":216,"byteLength":36},{"buffer":0,"byteOffset":252,"byteLength":12},{"buffer":0,"byteOffset":264,"byteLength":48}],
"accessors":[{"bufferView":0,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},{"bufferView":1,"componentType":5126,"count":2,"type":"VEC4"},{"bufferView":2,"componentType":5126,"count":2,"type":"VEC3"},{"bufferView":3,"componentType":5126,"count":2,"type":"MAT4"},{"bufferView":4,"componentType":5126,"count":2,"type":"VEC3"},{"bufferView":5,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},{"bufferView":6,"componentType":5121,"count":3,"type":"VEC4"},{"bufferView":7,"componentType":5126,"count":3,"type":"VEC4"}]}
JSON, bytes.count, encoded);
}

gltf_skins_and_animations_import :: (t: *Test) {
    asset, error := gltf_load(gltf_text());

    defer gltf_error_free(*error);
    assert(error.kind == .NONE);
    defer gltf_free(*asset);

    game := property_game();

    defer destroy_game(game);
    lib := animation_library(game);

    imported := import_gltf_skins_and_animations(*asset, lib);

    defer release_import(*imported);

    assert(imported.skins.count == 1 && imported.clips.count == 1 && imported.clip_skin[0] == 0);

    // The skin lists the child first; the skeleton puts the parent first and says how it moved.
    skeleton := get(*lib.assets.skeletons, imported.skins[0].skeleton);

    assert(skeleton != null && joint_count(skeleton) == 2 && validate_skeleton(skeleton));
    assert(imported.skins[0].joint_remap[0] == 1 && imported.skins[0].joint_remap[1] == 0);
    assert(skeleton.names[0] == "upper" && skeleton.names[1] == "lower");
    assert(skeleton.parents[0] == -1 && skeleton.parents[1] == 0);

    // The armature node's offset is folded into the root joint.
    assert(approx_equal(skeleton.bind[0].position, Vec3.{ 0, 11, 0 }, 0.0001));
    assert(approx_equal(skeleton.bind[1].position, Vec3.{ 0, 1, 0 }, 0.0001));
    assert(approx_equal(skeleton.inverse_bind[1].cols[3].y, -12, 0.0001) && approx_equal(skeleton.inverse_bind[0].cols[3].y, -11, 0.0001));

    clip := get(*lib.assets.animation_clips, imported.clips[0]);

    assert(clip != null && clip.duration == 1 && clip.channels.count == 3);
    assert(name_of(*lib.assets.animation_clips, imported.clips[0]) == "bend");

    pose := NewArray(2, Transform);

    defer array_free(pose);
    sample_clip(skeleton, clip, 0.5, pose);
    assert(approx_equal(pose[0].rotation.z, nlerp(Quat.IDENTITY, Quat.{ 0, 0, sqrt(0.5), sqrt(0.5) }, 0.5).z, 0.001));
    assert(approx_equal(pose[0].position, Vec3.{ 0, 11.5, 0 }, 0.0001)); // 1.5 plus the armature's 10
    assert(approx_equal(pose[1].position, Vec3.{ 0, 2, 0 }, 0.0001));

    // Played on an animator at time 0 the palette is the identity (the animation starts in bind pose).
    graph := add_graph(lib, make_single_clip_graph(imported.clips[0]));
    e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = imported.skins[0].skeleton, graph = graph });

    tick(game, 0);
    palette := skin_palette(game, e);

    assert(palette.count == 2);

    for m: palette {
        assert(approx_equal(m.cols[0].x, 1, 0.0001) && approx_equal(m.cols[1].y, 1, 0.0001) && approx_equal(m.cols[2].z, 1, 0.0001));
        assert(approx_equal(m.cols[3].x, 0, 0.001) && approx_equal(m.cols[3].y, 0, 0.001) && approx_equal(m.cols[3].z, 0, 0.001));
    }

    // Mesh joint numbers map through the remap.
    skin := Skin_Vertex.[.{ joints = .[0, 1, 0, 0], weights = .{ 0.5, 0.5, 0, 0 } }];

    remap_skin_joints(skin, imported.skins[0].joint_remap);
    assert(skin[0].joints[0] == 1 && skin[0].joints[1] == 0);
} @test

gltf_without_validation_is_refused :: (t: *Test) {
    game := property_game();

    defer destroy_game(game);
    asset: Gltf_Asset;
    imported := import_gltf_skins_and_animations(*asset, animation_library(game));

    defer release_import(*imported);
    assert(imported.skins.count == 0 && imported.clips.count == 0);
} @test

load_gltf_remaps_skinned_meshes :: (t: *Test) {
    game := property_game();

    defer destroy_game(game);
    lib := animation_library(game);

    model := import_gltf(*game.assets, gltf_text(), "robot.gltf", "");

    defer free_model(*model);
    assert(model.ok);

    // The loader called the animation import: skeletons and clips are in the library.
    imported := model_animation_import(lib, model.path);

    assert(imported != null && imported.skins.count == 1 && imported.clips.count == 1);
    assert(lib.assets.skeletons.live == 1 && lib.assets.animation_clips.live == 1);

    // The mesh's joint numbers (0 and 1 in the file) now name skeleton joints (1 and 0).
    skinned: *Mesh;

    for model.primitives {
        mesh := get(*game.assets.meshes, it.mesh);
        if mesh && mesh.skin.count skinned = mesh;
    }

    assert(skinned != null);
    assert(skinned.skin[0].joints[0] == 1 && skinned.skin[0].joints[1] == 0);
    assert(skinned.skin[0].weights.x == 0.75);
    assert(model.nodes[3].skin == 0);
} @test

Gauge_Mood :: enum s8 {
    LOW :: -1;
    HIGH :: 1;
}

Gauge :: struct {
    s8_: s8;
    s16_: s16;
    s32_: s32;
    s64_: s64;
    u8_: u8;
    u16_: u16;
    u32_: u32;
    u64_: u64;
    mood: Gauge_Mood;
}

property_integers_stop_at_the_ends_of_their_type :: (t: *Test) {
    game := property_game();

    defer destroy_game(game);
    e := spawn_with(*game.world, Gauge.{});

    // Two keys inside the range, and a curve between them that leaves it.
    clip: Property_Clip;

    defer release_asset(*clip);
    track := add_track(*clip, "Gauge.u8_");

    add_key(*track.curve, 0, 250);
    add_key(*track.curve, 1, 250);
    set_key_tangents(*track.curve, 0, 60, 60);
    set_key_tangents(*track.curve, 1, -60, -60);
    assert(curve_bounds(*track.curve).max_value > 256);
    expect_equal(apply_property_clip(*game.world, e, *clip, 0.5), 1);
    expect_equal(get(*game.world, e, Gauge).u8_, cast(u8) 255);

    write :: (game: *Game, e: Entity, value: float) {
        for string.["s8_", "s16_", "s32_", "s64_", "u8_", "u16_", "u32_", "u64_", "mood"] {
            binding := resolve_property(tprint("Gauge.%", it));
            assert(binding.valid);
            assert(write_property(*game.world, e, binding, value));
        }
    }

    write(game, e, 1.0e30);
    high := get(*game.world, e, Gauge).*;

    expect(high.s8_ == Property_Math.S8_MAX && high.s16_ == Property_Math.S16_MAX && high.s32_ == Property_Math.S32_MAX && high.s64_ == Property_Math.S64_MAX, tprint("%", high));
    expect(high.u8_ == Property_Math.U8_MAX && high.u16_ == Property_Math.U16_MAX && high.u32_ == Property_Math.U32_MAX && high.u64_ == Property_Math.U64_MAX, tprint("%", high));

    write(game, e, -1.0e30);
    low := get(*game.world, e, Gauge).*;

    expect(low.s8_ == Property_Math.S8_MIN && low.s16_ == Property_Math.S16_MIN && low.s32_ == Property_Math.S32_MIN && low.s64_ == Property_Math.S64_MIN, tprint("%", low));
    expect(low.u8_ == 0 && low.u16_ == 0 && low.u32_ == 0 && low.u64_ == 0, tprint("%", low));

    // Inside the range they round to the nearest, a signed enum included.
    write(game, e, 1.4);
    expect(get(*game.world, e, Gauge).mood == .HIGH && get(*game.world, e, Gauge).s32_ == 1);
    write_property(*game.world, e, resolve_property("Gauge.mood"), -1);
    expect(get(*game.world, e, Gauge).mood == .LOW);
} @test
