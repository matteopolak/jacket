// Skinning: joint matrices, the skin palette the renderer uploads, and a CPU reference.
//
// Palette layout for the GPU: one 4x4 matrix per joint, joints in skeleton order, each matrix
// `joint world * inverse bind` in the entity's local space (the mesh's model matrix then places it
// in the world). `Mat4` is column-major, so its `e` (or `write_palette_gpu`) is already the floats a
// shader reads as `mat4x4<f32>`, 64 bytes per joint, so a skeleton of N joints is an N * 64 byte
// storage buffer. A vertex's position is
// `sum(weight[i] * palette[joint[i]] * position)`.

// Solves IK, then computes joint matrices and the palette from the instance's local pose.
finish_pose :: (inst: *Animator_Instance, skeleton: *Skeleton) {
    apply_ik(inst, skeleton);

    for inst.pose {
        local := transform_matrix(it);
        parent := skeleton.parents[it_index];
        inst.model[it_index] = ifx parent >= 0 then inst.model[parent] * local else local;
        inst.palette[it_index] = inst.model[it_index] * skeleton.inverse_bind[it_index];
    }

    inst.stats.palette_matrices += inst.pose.count;
}

// The skin palette of an animator: one matrix per joint, empty if the entity has no animator.
// Valid until the next animation update.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// lib := enable_animation(game);
// skeleton := add_skeleton(lib, make_demo_arm());
// graph := add_graph(lib, make_single_clip_graph(add_clip(lib, make_demo_arm_clip())));
// e := spawn_with(*game.world, Transform.{}, Animator.{ skeleton = skeleton, graph = graph });
// tick(game, 1.0 / 60);
// assert(skin_palette(game, e).count == 3);
// ```
skin_palette :: (game: *Game, entity: Entity) -> [] Mat4 {
    inst := instance_of(game, entity);
    if !inst return .[];
    return inst.palette;
}

// The skeleton-space matrix of every joint of an animator (before multiplying the inverse bind).
joint_matrices :: (game: *Game, entity: Entity) -> [] Mat4 {
    inst := instance_of(game, entity);
    if !inst return .[];
    return inst.model;
}

// Writes a palette as column-major floats (16 per joint) into `out`, which must have room for
// `16 * palette.count`.
write_palette_gpu :: (out: [] float, palette: [] Mat4) {
    assert(out.count >= palette.count * 16);

    for matrix: palette {
        floats := matrix.e;
        first := it_index * 16;
        for k: 0..15 out[first + k] = floats[k];
    }
}

// Skins vertices on the CPU: `positions[i]` and `normals[i]` get the bind-pose vertex moved by the
// palette. The renderer does this on the GPU; this is the reference the tests check the palette
// against. Joints out of range of the palette are ignored.
//
// ```jai
// vertices := Vertex.[.{ position = Vec3.{ 1, 2, 3 }, normal = Vec3.{ 0, 1, 0 } }];
// skin := Skin_Vertex.[.{ joints = .[0, 0, 0, 0], weights = .{ 1, 0, 0, 0 } }];
// palette := Mat4.[Mat4.IDENTITY];
// positions: [1] Vec3;
// normals: [1] Vec3;
// skin_vertices(vertices, skin, palette, positions, normals);
// assert(positions[0] == Vec3.{ 1, 2, 3 } && normals[0] == Vec3.{ 0, 1, 0 });
// ```
skin_vertices :: (vertices: [] Vertex, skin: [] Skin_Vertex, palette: [] Mat4, positions: [] Vec3, normals: [] Vec3) {
    for vertex: vertices {
        s := skin[it_index];
        p := Vec3.{ 0, 0, 0 };
        n := Vec3.{ 0, 0, 0 };

        for j: 0..3 {
            w := s.weights.e[j];
            joint := cast(s64) s.joints[j];

            if w == 0 || joint >= palette.count continue;

            m := palette[joint];

            p += transform_point(m, vertex.position) * w;
            n += transform_vector(m, vertex.normal) * w;
        }

        positions[it_index] = p;
        normals[it_index] = normalize_or_zero(n);
    }
}
