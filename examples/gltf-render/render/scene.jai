// Loading: a glTF asset becomes a flat list of triangles in world space, ready to draw.

Triangle :: struct {
    position: [3] Vec3;
    normal: [3] Vec3;
    uv: [3] Vec2;
    material: s64; // into `Scene.materials`
}

Material :: struct {
    color := Vec3.{ 1, 1, 1 }; // linear light, multiplies the texture
    texture: Image; // RGBA8; no pixels when the material has none
}

Scene :: struct {
    triangles: [..] Triangle;
    materials: [..] Material;
    low, high: Vec3; // the box around every triangle
}

free_scene :: (scene: *Scene) {
    for *scene.materials free(*it.texture);

    array_free(scene.triangles);
    array_free(scene.materials);
}

// Reads a `.gltf` whose buffers are data URIs, or a `.glb`. Triangle primitives are drawn with
// their base colour and base colour texture; animation, skins and the rest of the PBR model are
// left out. On failure, `problem` says what was wrong, in temporary storage.
load_scene :: (bytes: string) -> Scene, problem: string {
    scene: Scene;
    problem := fill_scene(*scene, bytes);

    if problem {
        free_scene(*scene);

        return .{}, problem;
    }

    return scene, "";
}

#scope_file

fill_scene :: (scene: *Scene, bytes: string) -> problem: string {
    asset, error := gltf_load(bytes);

    if error.kind != .NONE {
        problem := tprint("% % %", error.kind, error.path, error.message);

        gltf_error_free(*error);

        return problem;
    }

    defer gltf_free(*asset);

    document := *asset.document;

    for document.materials {
        material: Material;
        pbr := it.pbr_metallic_roughness;

        if pbr {
            factor := pbr.base_color_factor;
            material.color = .{ factor[0], factor[1], factor[2] };

            if pbr.base_color_texture material.texture = load_texture(*asset, pbr.base_color_texture.index);
        }

        array_add(*scene.materials, material);
    }

    // The material of primitives that name none.
    array_add(*scene.materials, .{});

    worlds, ok := gltf_world_matrices(*asset);

    if !ok return "the node hierarchy cannot be resolved";

    defer array_free(worlds);

    scene.low = .{ FLOAT32_MAX, FLOAT32_MAX, FLOAT32_MAX };
    scene.high = -scene.low;

    for node: document.nodes {
        if node.mesh.state != .SET continue;

        world := worlds[it_index];
        // Normals go by the inverse transpose, which stays right when a node is scaled unevenly.
        inverted, invertible := inverse(world);

        if !invertible continue;

        normal_matrix := transpose(inverted);

        for primitive: document.meshes[node.mesh.value].primitives {
            problem := add_primitive(scene, *asset, primitive, world, normal_matrix);

            if problem return problem;
        }
    }

    if !scene.triangles.count return "there are no triangles to draw";

    return "";
}

// No pixels when the image lives in a file of its own, or cannot be decoded.
load_texture :: (asset: *Gltf_Asset, index: u32) -> Image {
    document := *asset.document;

    if index >= document.textures.count return .{};

    source := document.textures[index].source;

    if source.state != .SET || source.value >= document.images.count return .{};

    stored := document.images[source.value];

    if stored.buffer_view.state != .SET return .{};

    view := document.buffer_views[stored.buffer_view.value];
    bytes := slice(asset.buffers[view.buffer], view.byte_offset, view.byte_length);
    image, error := decode_image_as(cast([] u8) bytes, .RGBA8);

    if error.kind != .NONE return .{};

    return image;
}

add_primitive :: (scene: *Scene, asset: *Gltf_Asset, primitive: Gltf_Primitive, world: Mat4, normal_matrix: Mat4) -> problem: string {
    if primitive.mode != .TRIANGLES return "";

    attributes := primitive.attributes;
    found, accessor := table_find(*attributes, "POSITION");

    if !found return "";

    positions, error := gltf_unpack_vectors(asset, accessor, Vec3);

    if error.kind != .NONE return tprint("POSITION: %", error.message);

    defer free(positions.data);

    normals: [] Vec3;
    uvs: [] Vec2;

    defer free(normals.data);
    defer free(uvs.data);

    found, accessor = table_find(*attributes, "NORMAL");

    if found {
        normals, error = gltf_unpack_vectors(asset, accessor, Vec3);

        if error.kind != .NONE return tprint("NORMAL: %", error.message);
    }

    found, accessor = table_find(*attributes, "TEXCOORD_0");

    if found {
        uvs, error = gltf_unpack_vectors(asset, accessor, Vec2);

        if error.kind != .NONE return tprint("TEXCOORD_0: %", error.message);
    }

    indices: [..] u32;

    defer array_free(indices);

    if primitive.indices.state == .SET {
        cursor, start_error := gltf_accessor(asset, primitive.indices.value);

        if start_error.kind != .NONE return tprint("indices: %", start_error.message);

        while true {
            index, more, step := gltf_next_index(*cursor);

            if step.kind != .NONE return tprint("indices: %", step.message);
            if !more break;
            if index >= positions.count return "an index is past the last vertex";

            array_add(*indices, index);
        }
    } else {
        for 0..positions.count - 1 array_add(*indices, cast(u32) it);
    }

    material := scene.materials.count - 1;

    if primitive.material.state == .SET material = primitive.material.value;

    for first: 0..indices.count / 3 - 1 {
        triangle: Triangle;

        triangle.material = material;

        for corner: 0..2 {
            index := indices[first * 3 + corner];
            position := transform_point(world, positions[index]);

            triangle.position[corner] = position;

            for axis: 0..2 {
                scene.low[axis] = min(scene.low[axis], position[axis]);
                scene.high[axis] = max(scene.high[axis], position[axis]);
            }

            if index < normals.count triangle.normal[corner] = normalize(transform_vector(normal_matrix, normals[index]));
            if index < uvs.count triangle.uv[corner] = uvs[index];
        }

        // A node that mirrors turns its triangles round, and glTF says to turn them back.
        if determinant(world) < 0 {
            triangle.position[1], triangle.position[2] = triangle.position[2], triangle.position[1];
            triangle.normal[1], triangle.normal[2] = triangle.normal[2], triangle.normal[1];
            triangle.uv[1], triangle.uv[2] = triangle.uv[2], triangle.uv[1];
        }

        // Without normals the triangle is flat: all three face the way it does.
        if !normals.count {
            face := normalize(cross(triangle.position[1] - triangle.position[0], triangle.position[2] - triangle.position[0]));

            for *triangle.normal it.* = face;
        }

        array_add(*scene.triangles, triangle);
    }

    return "";
}
