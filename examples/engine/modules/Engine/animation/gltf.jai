// glTF skins and animations: converts them into `Skeleton`s and `Animation_Clip`s in a library.
//
// The mesh loader calls `import_gltf_skins_and_animations` with an asset it has already loaded and
// validated, and keeps the result to wire up skinned meshes:
//
//   * each glTF skin becomes a skeleton (`result.skins[i].skeleton`). glTF does not promise that a
//     skin lists parents before children; skeletons need that, so joints are sorted by depth and
//     `skins[i].joint_remap[k]` says which skeleton joint glTF joint `k` (the index vertices'
//     JOINTS_0 refer to) became. `remap_skin_joints` applies it to a mesh's `Skin_Vertex` array.
//     Often the remap is the identity.
//   * the transform of nodes above a skin's root joints (typically an armature object) is folded
//     into the root joints, so a skinned mesh renders with the entity at the scene's origin.
//   * each glTF animation becomes a clip (`result.clips[i]`) for the first skin it animates
//     (`result.clip_skin[i]`, -1 if it animates no joint). Channels for nodes that are not joints
//     of that skin and weights channels are skipped. Clips loop.
//
// ```jai,no_run
// asset, error := gltf_load(text);
// lib := enable_animation(game);
// imported := import_gltf_skins_and_animations(*asset, lib);
// defer release_import(*imported);
// ```

Gltf_Module :: #import "Extensions/Gltf";

// The skeleton made from one glTF skin.
Gltf_Skin_Import :: struct {
    skeleton: Skeleton_Handle;
    joint_remap: [..] u16; // glTF joint index (position in the skin's `joints`) to skeleton joint
}

// What an import made.
Gltf_Animation_Import :: struct {
    skins: [..] Gltf_Skin_Import; // one per glTF skin
    clips: [..] Clip_Handle; // one per glTF animation
    clip_skin: [..] s32; // the skin each clip plays on, or -1
}

// Frees an import's lists (the skeletons and clips stay in the library).
release_import :: (import: *Gltf_Animation_Import) {
    for *import.skins array_free(it.joint_remap);
    array_free(import.skins);
    array_free(import.clips);
    array_free(import.clip_skin);
}

// Rewrites a mesh's joint indices from glTF joint numbers to skeleton joints.
remap_skin_joints :: (skin: [] Skin_Vertex, remap: [] u16) {
    for *skin {
        for j: 0..3 {
            if cast(s64) it.joints[j] < remap.count it.joints[j] = remap[it.joints[j]];
        }
    }
}

// Converts the skins and animations of a loaded glTF asset into the library's skeletons and
// clips. Returns what it made; a skin or animation that cannot be read is skipped with a log
// line and leaves an empty handle in its place.
import_gltf_skins_and_animations :: (asset: *Gltf_Module.Gltf_Asset, lib: *Animation_Library) -> Gltf_Animation_Import {
    result: Gltf_Animation_Import;
    document := *asset.document;

    // Joint parents come from validation, which `gltf_load` has done.
    if asset.parents.count != document.nodes.count {
        log("glTF import: the asset has not been validated", level = .WARNING);
        return result;
    }

    // Per skin: node -> skeleton joint (or -1), and the transform folded into each root.
    node_joint: [..][..] s32;
    folds: [..][..] Transform;

    defer {
        for *node_joint array_free(it.*);
        array_free(node_joint);
        for *folds array_free(it.*);
        array_free(folds);
    }

    for skin_index: 0..document.skins.count - 1 {
        mapping: [..] s32;

        array_resize(*mapping, document.nodes.count);
        for *mapping it.* = -1;

        array_add(*node_joint, mapping);

        fold: [..] Transform;

        array_add(*folds, fold);

        entry := import_skin(asset, skin_index, *node_joint[skin_index], *folds[skin_index]);
        entry.skeleton = add(*lib.assets.skeletons, entry.skeleton_data, tprint("skin %", skin_index));
        array_add(*result.skins, .{ entry.skeleton, entry.joint_remap });
    }

    for document.animations {
        clip, skin_index := import_animation(asset, it, node_joint, folds);
        array_add(*result.clips, add(*lib.assets.animation_clips, clip, it.name));
        array_add(*result.clip_skin, skin_index);
    }

    return result;
}

// What `load_gltf` calls after it has brought in a file's geometry: imports the skins and
// animations into the active animation library (see `enable_animation`; nothing happens if
// animation is not enabled), remaps the joint indices of the model's skinned meshes to skeleton
// joints, and records the result so `model_animation_import` can find it by the model's path. Skin
// `i` of the file is `Model_Node.skin == i` and `imports.skins[i]`.
import_gltf_skins_and_animations :: (asset: *Gltf_Module.Gltf_Asset, model: *Model, assets: *Assets) {
    lib := active_animation_library;
    if !lib || (asset.document.skins.count == 0 && asset.document.animations.count == 0) return;

    imported := import_gltf_skins_and_animations(asset, lib);

    // Meshes keep the file's joint numbers; skeleton joints are in a different order.
    done: [..] Mesh_Handle;
    done.allocator = temp;

    for node: model.nodes {
        if node.skin < 0 || node.skin >= imported.skins.count || node.mesh < 0 continue;

        source := model.meshes[node.mesh];

        for p: source.first..source.first + source.count - 1 {
            handle := model.primitives[p].mesh;
            seen := false;

            for done if it == handle seen = true;
            if seen continue;

            mesh := get(*assets.meshes, handle);
            if !mesh continue;

            remap_skin_joints(mesh.skin, imported.skins[node.skin].joint_remap);
            touch(*assets.meshes, handle);
            array_add(*done, handle);
        }
    }

    array_add(*lib.model_imports, .{ path = model.path, imported = imported });
}

// What `load_gltf` imported for the model loaded from `path` (its `Model.path`), or null.
model_animation_import :: (lib: *Animation_Library, path: string) -> *Gltf_Animation_Import {
    for *lib.model_imports if it.path == path return *it.imported;
    return null;
}

// A model's import, recorded in the library.
Gltf_Model_Import :: struct {
    path: string;
    imported: Gltf_Animation_Import;
}

#scope_file

Skin_Entry :: struct {
    skeleton: Skeleton_Handle;
    skeleton_data: Skeleton;
    joint_remap: [..] u16;
}

to_vector3 :: (v: $V) -> Vec3 {
    return .{ v.x, v.y, v.z };
}

to_quaternion :: (q: $Q) -> Quat {
    return .{ q.x, q.y, q.z, q.w };
}

// Builds one skeleton. `node_joint` gets node -> joint, `fold` the per-joint folded ancestor
// transform (identity unless the joint is a root under a transformed node).
import_skin :: (asset: *Gltf_Module.Gltf_Asset, skin_index: s64, node_joint: *[..] s32, fold: *[..] Transform) -> Skin_Entry {
    document := *asset.document;
    skin := document.skins[skin_index];
    count := skin.joints.count;
    entry: Skin_Entry;

    // Position in the skin's joint list of each node, or -1.
    position_of: [..] s32;
    position_of.allocator = temp;
    array_resize(*position_of, document.nodes.count);
    for *position_of it.* = -1;
    for skin.joints position_of[it] = cast(s32) it_index;

    // Depth among joints orders them parent first.
    depth: [..] s32;
    depth.allocator = temp;
    array_resize(*depth, count);

    for 0..count - 1 {
        node := cast(s64) skin.joints[it];
        parent := asset.parents[node];

        while parent >= 0 {
            if position_of[parent] >= 0 depth[it] += 1;
            parent = asset.parents[parent];
        }
    }

    order: [..] s32;
    order.allocator = temp;

    for 0..count - 1 {
        at := order.count;
        while at > 0 && depth[order[at - 1]] > depth[it] at -= 1;
        array_insert_at(*order, cast(s32) it, at);
    }

    array_resize(*entry.joint_remap, count);

    for rank: 0..count - 1 {
        position := order[rank];
        entry.joint_remap[position] = cast(u16) rank;
        node_joint.*[skin.joints[position]] = cast(s32) rank;
    }

    array_resize(fold, count);

    for rank: 0..count - 1 {
        position := order[rank];
        node_index := cast(s64) skin.joints[position];
        node := document.nodes[node_index];

        // The nearest ancestor that is a joint of this skin.
        parent_joint: s32 = -1;
        ancestor := asset.parents[node_index];

        while ancestor >= 0 && position_of[ancestor] < 0 ancestor = asset.parents[ancestor];
        if ancestor >= 0 parent_joint = node_joint.*[ancestor];

        // A matrix that does not split into parts (shear, zero scale) counts as the identity.
        local := Transform.{};
        translation, rotation, scale, split := Gltf_Module.gltf_node_trs(node);

        if split local = .{ to_vector3(translation), to_quaternion(rotation), to_vector3(scale) };

        fold.*[rank] = .{};

        if parent_joint < 0 && asset.parents[node_index] >= 0 {
            world, found := Gltf_Module.gltf_node_world(asset, asset.parents[node_index]);
            a_t, a_r, a_s, decomposed := Gltf_Module.gltf_decompose(world);

            if found && decomposed {
                above := Transform.{ to_vector3(a_t), to_quaternion(a_r), to_vector3(a_s) };
                fold.*[rank] = above;
                local = compose(above, local);
            }
        }

        name := ifx node.name.count then node.name else tprint("joint %", position);

        add_joint(*entry.skeleton_data, name, parent_joint, local);
    }

    // Inverse bind matrices; identity when the skin has none.
    if skin.inverse_bind_matrices.state == .SET {
        floats, error := Gltf_Module.gltf_unpack_floats(asset, cast(s64) skin.inverse_bind_matrices.value);

        defer Gltf_Module.gltf_error_free(*error);

        if error.kind == .NONE && floats.count >= count * 16 {
            for position: 0..count - 1 {
                m: Mat4;
                for 0..15 m.e[it] = floats[position * 16 + it]; // glTF and Mat4 are both column-major
                entry.skeleton_data.inverse_bind[entry.joint_remap[position]] = m;
            }
        }

        free(floats.data);
    }

    return entry;
}

// Builds a clip for the first skin the animation animates; returns it and the skin's index.
import_animation :: (asset: *Gltf_Module.Gltf_Asset, animation: Gltf_Module.Gltf_Animation, node_joint: [][..] s32, folds: [][..] Transform) -> Animation_Clip, s32 {
    clip: Animation_Clip;

    skin_index: s32 = -1;

    for channel: animation.channels {
        if channel.target.node.state != .SET continue;

        for mapping: node_joint {
            if mapping[channel.target.node.value] >= 0 {
                skin_index = cast(s32) it_index;
                break;
            }
        }

        if skin_index >= 0 break;
    }

    if skin_index < 0 return clip, -1;

    for channel: animation.channels {
        if channel.target.node.state != .SET continue;

        joint := node_joint[skin_index][channel.target.node.value];
        if joint < 0 continue;

        kind: Channel_Kind;

        if channel.target.path == {
            case .TRANSLATION; kind = .TRANSLATION;
            case .ROTATION; kind = .ROTATION;
            case .SCALE; kind = .SCALE;
            case; continue;
        }

        sampler := animation.samplers[channel.sampler];
        times, time_error := Gltf_Module.gltf_unpack_floats(asset, cast(s64) sampler.input);
        values, value_error := Gltf_Module.gltf_unpack_floats(asset, cast(s64) sampler.output);

        defer {
            Gltf_Module.gltf_error_free(*time_error);
            Gltf_Module.gltf_error_free(*value_error);
            if time_error.kind == .NONE free(times.data);
            if value_error.kind == .NONE free(values.data);
        }

        if time_error.kind != .NONE || value_error.kind != .NONE continue;

        interpolation := Interpolation.LINEAR;
        if sampler.interpolation == .STEP interpolation = .STEP;
        if sampler.interpolation == .CUBICSPLINE interpolation = .CUBIC;

        lanes := ifx kind == .ROTATION then 4 else 3;
        stride: s64 = ifx interpolation == .CUBIC then 3 else 1;

        if values.count < times.count * stride * lanes continue;

        fold := folds[skin_index][joint];
        out: [..] Vec4;
        out.allocator = temp;

        for 0..times.count * stride - 1 {
            at := it * lanes;
            v := Vec4.{ values[at], values[at + 1], values[at + 2], ifx lanes == 4 then values[at + 3] else 0.0 };
            is_tangent := interpolation == .CUBIC && it % 3 != 1;
            array_add(*out, fold_value(kind, fold, v, is_tangent));
        }

        float_times: [..] float;
        float_times.allocator = temp;
        for times array_add(*float_times, it);

        add_channel(*clip, joint, kind, interpolation, float_times, out);
    }

    return clip, skin_index;
}

// A channel value seen through the transform folded into a root joint. Tangents are directions,
// so translations lose the offset.
fold_value :: (kind: Channel_Kind, fold: Transform, v: Vec4, tangent: bool) -> Vec4 {
    if kind == .TRANSLATION {
        p := fold.rotation * (.{ v.x, v.y, v.z } * fold.scale);
        if !tangent p += fold.position;
        return .{ p.x, p.y, p.z, 0 };
    }

    if kind == .ROTATION {
        // Multiplication by a fixed rotation is linear, so it applies to tangents too.
        q := fold.rotation * Quat.{ v.x, v.y, v.z, v.w };
        return .{ q.x, q.y, q.z, q.w };
    }

    s := Vec3.{ v.x, v.y, v.z } * fold.scale;

    return .{ s.x, s.y, s.z, 0 };
}
