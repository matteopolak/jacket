// A node's transform relative to its parent, as a `Mat4` from `Extensions/Linear`. A node with a
// `matrix` uses it as it is, since glTF stores matrices in the column-major order `Mat4` uses;
// otherwise the result is translation times rotation times scale, with absent parts as identity.
// Rotation is the `[x, y, z, w]` quaternion. The node must come from a loaded or validated asset,
// which checks the lengths.
//
// ```jai
// #import "Extensions/Linear";
//
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"translation\":[1,2,3],\"scale\":[2,2,2]}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// local := gltf_node_local(asset.document.nodes[0]);
// assert(transform_point(local, Vec3.ONE) == Vec3.{ 3, 4, 5 });
// ```
gltf_node_local :: (node: Gltf_Node) -> Mat4 {
    result: Mat4;

    if node.matrix.count == 16 {
        for 0..15 result.e[it] = node.matrix[it];

        return result;
    }

    translation, rotation, scale := gltf_node_parts(node);

    return from_scale_rotation_translation(Mat4, scale, rotation, translation);
}

// A node's translation, rotation and scale, the parts of [gltf_node_local]: the node's own
// `translation`, `rotation` and `scale`, with absent ones as zero, no turn and one. A node with a
// `matrix` has its matrix split with [gltf_decompose], and `ok` is false when it has no such parts.
//
// ```jai
// #import "Extensions/Linear";
//
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"translation\":[1,2,3]}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// translation, rotation, scale, ok := gltf_node_trs(asset.document.nodes[0]);
// assert(ok && translation == Vec3.{ 1, 2, 3 } && rotation == Quat.IDENTITY && scale == Vec3.ONE);
// ```
gltf_node_trs :: (node: Gltf_Node) -> translation: Vec3, rotation: Quat, scale: Vec3, ok: bool {
    if node.matrix.count == 16 return gltf_decompose(gltf_node_local(node));

    translation, rotation, scale := gltf_node_parts(node);

    return translation, rotation, scale, true;
}

// A node's transform in the scene: its local matrix after those of its ancestors, root first. The
// parent of every node is indexed once by [gltf_load] or [gltf_validate], so each call only walks
// up the chain. It gives false for an index out of range, or an asset that was never validated.
//
// ```jai
// #import "Extensions/Linear";
//
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"translation\":[1,0,0],\"children\":[1]},{\"translation\":[0,2,0]}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// world, ok := gltf_node_world(*asset, 1);
// assert(ok);
// assert(transform_point(world, Vec3.ZERO) == Vec3.{ 1, 2, 0 });
// ```
gltf_node_world :: (asset: *Gltf_Asset, index: s64) -> Mat4, bool {
    nodes := asset.document.nodes;
    if index < 0 || index >= nodes.count || asset.parents.count != nodes.count return Mat4.IDENTITY, false;

    result := gltf_node_local(nodes[index]);
    parent := asset.parents[index];

    for 1..nodes.count {
        if parent < 0 break;

        result = gltf_node_local(nodes[parent]) * result;
        parent = asset.parents[parent];
    }

    return result, parent < 0;
}

// The world matrices of every node, indexed like `asset.document.nodes`. Each node's chain is
// folded once and shared with its descendants, so the whole scene costs one multiply per node where
// calling [gltf_node_world] per node walks every ancestor chain again. It gives false and no
// matrices for an asset that was never validated. The caller frees the array with `array_free`.
//
// ```jai
// #import "Extensions/Linear";
//
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"translation\":[1,0,0],\"children\":[1]},{\"translation\":[0,2,0]}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// worlds, ok := gltf_world_matrices(*asset);
// assert(ok);
// defer array_free(worlds);
// assert(transform_point(worlds[1], Vec3.ZERO) == Vec3.{ 1, 2, 0 });
// ```
gltf_world_matrices :: (asset: *Gltf_Asset) -> [] Mat4, bool {
    nodes := asset.document.nodes;
    parents := asset.parents;

    if parents.count != nodes.count return .[], false;

    worlds: [] Mat4;

    array_resize(*worlds, nodes.count);

    done := NewArray(nodes.count, bool, initialized = true,, temp);
    chain: [..] s64;

    chain.allocator = temp;

    for 0..nodes.count - 1 {
        if done[it] continue;

        chain.count = 0;
        cursor: s64 = it;

        while cursor >= 0 && !done[cursor] {
            array_add(*chain, cursor);
            cursor = parents[cursor];
        }

        base := Mat4.IDENTITY;
        if cursor >= 0 base = worlds[cursor];

        for #v2 < chain {
            base = base * gltf_node_local(nodes[it]);
            worlds[it] = base;
            done[it] = true;
        }
    }

    return worlds, true;
}

// Splits an affine matrix, such as a node's world matrix, into translation, rotation and scale, the
// parts a node's `translation`, `rotation` and `scale` hold. A mirror is carried by a negative `x`
// scale. It gives false for a matrix that has no such parts: a projection, a zero scale, or shear,
// where the columns are not at right angles.
//
// ```jai
// #import "Extensions/Linear";
//
// asset, error := gltf_load("{\"asset\":{\"version\":\"2.0\"},\"nodes\":[{\"translation\":[1,2,3],\"scale\":[2,2,2]}]}");
// assert(error.kind == .NONE);
// defer gltf_free(*asset);
// translation, rotation, scale, ok := gltf_decompose(gltf_node_local(asset.document.nodes[0]));
// assert(ok);
// assert(translation == Vec3.{ 1, 2, 3 } && scale == Vec3.{ 2, 2, 2 } && rotation == Quat.IDENTITY);
// ```
gltf_decompose :: (m: Mat4) -> translation: Vec3, rotation: Quat, scale: Vec3, ok: bool {
    if m.cols[0].w != 0 || m.cols[1].w != 0 || m.cols[2].w != 0 || Math.abs(m.cols[3].w - 1) > 0.000001 return .{}, Quat.IDENTITY, .{}, false;

    x, y, z := truncate(m.cols[0]), truncate(m.cols[1]), truncate(m.cols[2]);
    size := Vec3.{ length(x), length(y), length(z) };

    if size.x < 0.0000001 || size.y < 0.0000001 || size.z < 0.0000001 return .{}, Quat.IDENTITY, .{}, false;

    x, y, z = x / size.x, y / size.y, z / size.z;

    if Math.abs(dot(x, y)) > 0.0001 || Math.abs(dot(x, z)) > 0.0001 || Math.abs(dot(y, z)) > 0.0001 return .{}, Quat.IDENTITY, .{}, false;

    // A left-handed frame is a mirror: move it to x so what remains is a rotation.
    if dot(cross(x, y), z) < 0 {
        size.x = -size.x;
        x = -x;
    }

    return truncate(m.cols[3]), normalize(from_mat(Quat, from_cols(x, y, z))), size, true;
}

#scope_module

// The parts of a node without a `matrix`; absent ones are zero, no turn and one.
gltf_node_parts :: (node: Gltf_Node) -> translation: Vec3, rotation: Quat, scale: Vec3 {
    translation := Vec3.ZERO;
    rotation := Quat.IDENTITY;
    scale := Vec3.ONE;

    if node.translation.count == 3 translation = .{ node.translation[0], node.translation[1], node.translation[2] };
    if node.rotation.count == 4 rotation = .{ node.rotation[0], node.rotation[1], node.rotation[2], node.rotation[3] };
    if node.scale.count == 3 scale = .{ node.scale[0], node.scale[1], node.scale[2] };

    return translation, rotation, scale;
}
