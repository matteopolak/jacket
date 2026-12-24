// The model the program renders when none is given: a ring and a box on a chequered floor, built
// here as a binary glTF (GLB), so the example needs no model file.

// A GLB is a header, a JSON chunk that describes the scene and a binary chunk the JSON points into.
demo_model :: () -> string {
    b: Model_Builder;

    defer free_buffers(*b);

    floor := floor_mesh(*b);
    ring := torus_mesh(*b, 1.0, 0.35, 48, 24);
    box := box_mesh(*b);
    checker := add_checker(*b);

    json: String_Builder;

    append(*json, #string JSON
{
"asset": {"version": "2.0"},
"scene": 0,
"scenes": [{"nodes": [0, 1, 2]}],
"nodes": [
  {"name": "floor", "mesh": 0},
  {"name": "ring", "mesh": 1, "translation": [-0.7, 1.35, 0], "rotation": [0.7071068, 0, 0, 0.7071068]},
  {"name": "box", "mesh": 2, "translation": [1.3, 0.5, 0.4], "rotation": [0, 0.3420201, 0, 0.9396926], "scale": [0.5, 0.5, 0.5]}
],
"materials": [
  {"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}},
  {"pbrMetallicRoughness": {"baseColorFactor": [0.85, 0.35, 0.05, 1]}},
  {"pbrMetallicRoughness": {"baseColorFactor": [0.05, 0.25, 0.7, 1]}}
],
"textures": [{"source": 0}],

JSON);

    mesh :: (json: *String_Builder, part: Part, material: int, last := false) {
        print_to_builder(json, "  {\"primitives\": [{\"attributes\": {\"POSITION\": %, \"NORMAL\": %, \"TEXCOORD_0\": %}, \"indices\": %, \"material\": %}]}%\n",
            part.position, part.normal, part.uv, part.indices, material, ifx last then "" else ",");
    }

    append(*json, "\"meshes\": [\n");
    mesh(*json, floor, 0);
    mesh(*json, ring, 1);
    mesh(*json, box, 2, true);
    print_to_builder(*json, "],\n\"images\": [{\"bufferView\": %, \"mimeType\": \"image/png\"}],\n", checker);
    print_to_builder(*json, "\"accessors\": [%],\n", builder_to_string(*b.accessors,, temp));
    print_to_builder(*json, "\"bufferViews\": [%],\n", builder_to_string(*b.views,, temp));
    print_to_builder(*json, "\"buffers\": [{\"byteLength\": %}]\n}", b.data.count);

    text := builder_to_string(*json,, temp);

    // Each chunk's length is a multiple of 4: JSON is padded with spaces, binary with zeros.
    text_padding := (4 - text.count % 4) % 4;

    pad(*b.data);

    glb: String_Builder;

    append(*glb, "glTF");
    put_u32(*glb, 2);
    put_u32(*glb, 12 + 8 + text.count + text_padding + 8 + b.data.count);
    put_u32(*glb, text.count + text_padding);
    append(*glb, "JSON");
    append(*glb, text);

    for 1..text_padding append(*glb, " ");

    put_u32(*glb, b.data.count);
    append(*glb, "BIN\0");
    append(*glb, cast(string) b.data);

    return builder_to_string(*glb);
}

#scope_file

// The binary chunk and the two JSON lists that say what is where in it.
Model_Builder :: struct {
    data: [..] u8;
    views: String_Builder;
    accessors: String_Builder;
    view_count: int;
    accessor_count: int;
}

// The accessor numbers of one mesh.
Part :: struct {
    position, normal, uv, indices: int;
}

Vertex :: struct {
    position: Vec3;
    normal: Vec3;
    uv: Vec2;
}

FLOAT :: 5126;
UNSIGNED_SHORT :: 5123;

free_buffers :: (b: *Model_Builder) {
    array_free(b.data);
    free_buffers(*b.views);
    free_buffers(*b.accessors);
}

put_u32 :: (builder: *String_Builder, value: int) {
    for 0..3 append(builder, cast,trunc(u8) (value >> (it * 8)));
}

pad :: (data: *[..] u8) {
    while data.count % 4 array_add(data, 0);
}

add_view :: (b: *Model_Builder, bytes: [] u8) -> int {
    pad(*b.data);

    if b.view_count append(*b.views, ",");

    print_to_builder(*b.views, "{\"buffer\": 0, \"byteOffset\": %, \"byteLength\": %}", b.data.count, bytes.count);

    for bytes array_add(*b.data, it);

    b.view_count += 1;

    return b.view_count - 1;
}

add_accessor :: (b: *Model_Builder, view: int, component: int, count: int, type: string, bounds := "") -> int {
    if b.accessor_count append(*b.accessors, ",");

    print_to_builder(*b.accessors, "{\"bufferView\": %, \"componentType\": %, \"count\": %, \"type\": \"%\"%}", view, component, count, type, bounds);
    b.accessor_count += 1;

    return b.accessor_count - 1;
}

add_mesh :: (b: *Model_Builder, vertices: [] Vertex, indices: [] u16) -> Part {
    positions: [..] Vec3;
    normals: [..] Vec3;
    uvs: [..] Vec2;

    defer {
        array_free(positions);
        array_free(normals);
        array_free(uvs);
    }

    low := vertices[0].position;
    high := low;

    for vertices {
        array_add(*positions, it.position);
        array_add(*normals, it.normal);
        array_add(*uvs, it.uv);

        for axis: 0..2 {
            low[axis] = min(low[axis], it.position[axis]);
            high[axis] = max(high[axis], it.position[axis]);
        }
    }

    bytes_of :: (values: [] $T) -> [] u8 {
        return .{ values.count * size_of(T), cast(*u8) values.data };
    }

    count := vertices.count;
    // glTF asks every POSITION accessor for the box around it.
    bounds := tprint(", \"min\": [%, %, %], \"max\": [%, %, %]", low.x, low.y, low.z, high.x, high.y, high.z);

    part: Part;

    part.position = add_accessor(b, add_view(b, bytes_of(positions)), FLOAT, count, "VEC3", bounds);
    part.normal = add_accessor(b, add_view(b, bytes_of(normals)), FLOAT, count, "VEC3");
    part.uv = add_accessor(b, add_view(b, bytes_of(uvs)), FLOAT, count, "VEC2");
    part.indices = add_accessor(b, add_view(b, bytes_of(indices)), UNSIGNED_SHORT, indices.count, "SCALAR");

    return part;
}

// Two triangles over four corners given anticlockwise from the front.
add_quad :: (vertices: *[..] Vertex, indices: *[..] u16, corners: [4] Vec3, normal: Vec3, uv_scale: float) {
    first := cast(u16) vertices.count;
    uvs := Vec2.[.{ 0, 0 }, .{ uv_scale, 0 }, .{ uv_scale, uv_scale }, .{ 0, uv_scale }];

    for corners array_add(vertices, .{ it, normal, uvs[it_index] });
    for u16.[0, 1, 2, 0, 2, 3] array_add(indices, first + it);
}

floor_mesh :: (b: *Model_Builder) -> Part {
    vertices: [..] Vertex;
    indices: [..] u16;

    defer {
        array_free(vertices);
        array_free(indices);
    }

    add_quad(*vertices, *indices, .[.{ -3, 0, 3 }, .{ 3, 0, 3 }, .{ 3, 0, -3 }, .{ -3, 0, -3 }], .{ 0, 1, 0 }, 3);

    return add_mesh(b, vertices, indices);
}

box_mesh :: (b: *Model_Builder) -> Part {
    vertices: [..] Vertex;
    indices: [..] u16;

    defer {
        array_free(vertices);
        array_free(indices);
    }

    // For each face: its normal, and the two directions along it, chosen so that right x up = normal.
    faces := Vec3.[
        .{ 1, 0, 0 }, .{ 0, 0, -1 }, .{ 0, 1, 0 },
        .{ -1, 0, 0 }, .{ 0, 0, 1 }, .{ 0, 1, 0 },
        .{ 0, 1, 0 }, .{ 1, 0, 0 }, .{ 0, 0, -1 },
        .{ 0, -1, 0 }, .{ 1, 0, 0 }, .{ 0, 0, 1 },
        .{ 0, 0, 1 }, .{ 1, 0, 0 }, .{ 0, 1, 0 },
        .{ 0, 0, -1 }, .{ -1, 0, 0 }, .{ 0, 1, 0 },
    ];

    for 0..5 {
        normal := faces[it * 3];
        right := faces[it * 3 + 1];
        up := faces[it * 3 + 2];

        add_quad(*vertices, *indices, .[normal - right - up, normal + right - up, normal + right + up, normal - right + up], normal, 1);
    }

    return add_mesh(b, vertices, indices);
}

// A ring around the y axis: `radius` to the middle of the tube, `tube` the tube's own radius.
torus_mesh :: (b: *Model_Builder, radius: float, tube: float, around: int, across: int) -> Part {
    vertices: [..] Vertex;
    indices: [..] u16;

    defer {
        array_free(vertices);
        array_free(indices);
    }

    for i: 0..around {
        u := TAU * i / around;

        for j: 0..across {
            v := TAU * j / across;
            normal := Vec3.{ cos(v) * cos(u), sin(v), cos(v) * sin(u) };
            position := Vec3.{ cos(u) * radius, 0, sin(u) * radius } + normal * tube;

            array_add(*vertices, .{ position, normal, .{ cast(float) i / around, cast(float) j / across } });
        }
    }

    row := across + 1;

    for i: 0..around - 1 {
        for j: 0..across - 1 {
            a := cast(u16) (i * row + j);
            c := cast(u16) ((i + 1) * row + j);

            for u16.[a, a + 1, c, c, a + 1, c + 1] array_add(*indices, it);
        }
    }

    return add_mesh(b, vertices, indices);
}

// A 64 by 64 chequered PNG, stored in the binary chunk like any other data.
add_checker :: (b: *Model_Builder) -> int {
    image := make_image(64, 64, .RGB8);

    defer free(*image);

    for y: 0..63 {
        for x: 0..63 {
            light := ((x / 32) + (y / 32)) % 2 == 0;
            value: u8 = ifx light then 200 else 70;

            for 0..2 image.pixels[(y * 64 + x) * 3 + it] = value;
        }
    }

    png, error := encode_image(image, .PNG);

    assert(error.kind == .NONE);
    defer array_free(png);

    return add_view(b, png);
}
