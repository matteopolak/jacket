// Many objects may use one accessor, mesh, tree or skeleton. Each is read once, so a small file cannot
// ask for the product of the two, and every user is still held to its own limits.
#import "Basic";
#import "Extensions/Gltf";

ELEMENTS :: 5000; // in each accessor
USERS :: 5000; // of each accessor

// The bytes before each buffer view, in elements' worth: zeros, weights, normals, times, rotations, matrices.
STARTS :: s64.[0, 12, 16, 28, 32, 48, 112];

DOCUMENT :: #string END
{"asset":{"version":"2.0"},"extensionsUsed":["EXT_texture_webp"],
"buffers":[{"byteLength":%2,"uri":"zeros"}],
"bufferViews":[%3],
"accessors":[
 {"bufferView":0,"componentType":5126,"count":%1,"type":"VEC3","min":[0,0,0],"max":[0,0,0]},
 {"bufferView":0,"componentType":5121,"count":%1,"type":"SCALAR"},
 {"bufferView":0,"componentType":5121,"count":%1,"type":"VEC4"},
 {"bufferView":0,"componentType":5121,"count":%1,"type":"VEC4"},
 {"bufferView":0,"componentType":5126,"count":%1,"type":"VEC3"},
 {"componentType":5126,"count":%1,"type":"SCALAR","min":[0],"max":[%1]},
 {"componentType":5126,"count":%1,"type":"VEC4"},
 {"componentType":5126,"count":%1,"type":"MAT4"},
 {"bufferView":0,"componentType":5126,"count":2,"type":"VEC3","min":[0,0,0],"max":[0,0,0]}],
"nodes":[{"children":[1]},{}],
"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
"skins":[{"joints":[0,1],"skeleton":0}],
"animations":[{"samplers":[{"input":5,"output":6}],"channels":[{"sampler":0,"target":{"node":0,"path":"rotation"}}]}]}
END

expect :: (asset: *Gltf_Asset, message: string, path: string, options := Gltf_Options.{}, loc := #caller_location) {
    error := gltf_validate(asset, options);

    assert(error.message == message && error.path == path, "% at % (line %)", error.message, error.path, loc.line_number);
    gltf_error_free(*error);
}

valid :: (asset: *Gltf_Asset, loc := #caller_location) {
    expect(asset, "", "", loc = loc);
}

copies :: (value: $T, count: s64) -> [] T {
    result := NewArray(count, T);
    for *result it.* = value;

    return result;
}

view_of :: (asset: *Gltf_Asset, accessor: s64, view: u32) {
    asset.document.accessors[accessor].buffer_view = .{ state = .SET, value = view };
}

// The asset all checks start from, with real values behind every accessor.
make_asset :: () -> Gltf_Asset {
    views: String_Builder;

    defer free_buffers(*views);

    for 0..STARTS.count - 2 {
        if it append(*views, ",");
        print(*views, "{\"buffer\":0,\"byteOffset\":%,\"byteLength\":%}", STARTS[it] * ELEMENTS, (STARTS[it + 1] - STARTS[it]) * ELEMENTS);
    }

    size := STARTS[STARTS.count - 1] * ELEMENTS;
    resolver := Gltf_Resolver.{ resolve = (user: *void, uri: string, limit: s64) -> string, bool {
        zeros := alloc_string(STARTS[STARTS.count - 1] * ELEMENTS);
        memset(zeros.data, 0, zeros.count);

        return zeros, true;
    } };

    // Loading checks the zeros, so the accessors that need other values get their views after it.
    text := tprint(DOCUMENT, ELEMENTS, size, builder_to_string(*views,, temp));
    asset, error := gltf_load(text, resolver);

    if error.kind != .NONE print("% %\n", error.message, error.path);

    assert(error.kind == .NONE);

    weights := asset.buffers[0].data + STARTS[1] * ELEMENTS;
    normals := asset.buffers[0].data + STARTS[2] * ELEMENTS;
    times := asset.buffers[0].data + STARTS[3] * ELEMENTS;
    rotations := asset.buffers[0].data + STARTS[4] * ELEMENTS;
    matrices := asset.buffers[0].data + STARTS[5] * ELEMENTS;

    for 0..ELEMENTS - 1 {
        weights[it * 4] = 255;
        put_float(normals, it * 3, 1);
        put_float(times, it, cast(float32) it);
        put_float(rotations, it * 4 + 3, 1);

        for corner: 0..3 {
            put_float(matrices, it * 16 + corner * 5, 1);
        }
    }

    asset.document.accessors[3].normalized = true;
    for u32.[1, 2, 3, 4, 5] view_of(*asset, 3 + it_index, it);

    return asset;
}

// Writes `value` as float `index` of `buffer`, in glTF's little-endian order on any machine.
put_float :: (buffer: *u8, index: int, value: float32) {
    bits := (cast(*u32) *value).*;
    for byte: 0..3 buffer[index * 4 + byte] = cast,trunc(u8) (bits >> cast(u32) (byte * 8));
}

primitives :: () {
    asset := make_asset();
    d := *asset.document;
    primitive := *d.meshes[0].primitives[0];

    table_set(*primitive.attributes, "NORMAL", 4);
    table_set(*primitive.attributes, "JOINTS_0", 2);
    table_set(*primitive.attributes, "WEIGHTS_0", 3);
    d.nodes[0].mesh = .{ state = .SET, value = 0 };
    d.nodes[0].skin = .{ state = .SET, value = 0 };
    d.meshes[0].primitives = copies(primitive.*, USERS);
    d.nodes = copies(d.nodes[1], USERS);
    d.nodes[0].children = u32.[1];
    for *d.nodes if it_index != 1 {
        it.mesh = .{ state = .SET, value = 0 };
        it.skin = .{ state = .SET, value = 0 };
    }

    valid(*asset);

    // The same vertices with another skin's fewer joints: index 1 fits the first mesh only.
    asset.buffers[0].data[0] = 1; // the first joint, the first index and part of a position
    d.accessors[0].buffer_view.state = .MISSING;
    d.accessors[8].buffer_view.state = .MISSING;
    valid(*asset);

    d.skins = .[d.skins[0], d.skins[0]];
    d.skins[1].joints = u32.[0];
    d.skins[1].skeleton.state = .MISSING;
    d.meshes = .[d.meshes[0], d.meshes[0]];
    d.nodes = .[d.nodes[0], d.nodes[1], d.nodes[2]];
    d.nodes[2].mesh.value = 1;
    d.nodes[2].skin.value = 1;
    expect(*asset, "joint index exceeds skin", "/meshes/1/primitives/0");
    d.nodes[2].skin.value = 0;
    valid(*asset);

    // The same indices with fewer vertices.
    plain := d.meshes[0].primitives[0];

    plain.attributes = .{};
    table_set(*plain.attributes, "POSITION", 0);
    fewer := plain;

    fewer.attributes = .{};
    table_set(*fewer.attributes, "POSITION", 8);
    d.accessors[8].count = 1;
    d.nodes = .[d.nodes[1], d.nodes[1]];
    d.skins = .[];
    d.meshes[0].primitives = .[plain, fewer];
    expect(*asset, "index exceeds vertex count or is primitive restart", "/meshes/0/primitives/1");
    d.accessors[8].count = 2;
    valid(*asset);
}

// Joints and weights pair up in more ways than there are accessors, so new pairs use up the buffer budget.
pairs :: () {
    asset := make_asset();
    d := *asset.document;
    joints := d.accessors[2];
    weights := d.accessors[3];

    d.accessors = .[d.accessors[0], joints, joints, joints, weights, weights, weights];
    for *d.accessors it.count = 100;

    d.animations = .[];
    d.nodes[0].mesh = .{ state = .SET, value = 0 };
    d.nodes[0].skin = .{ state = .SET, value = 0 };

    list: [..] Gltf_Primitive;

    for joint: u32.[1, 2, 3] for weight : u32.[4, 5, 6] {
        primitive: Gltf_Primitive;

        table_set(*primitive.attributes, "POSITION", 0);
        table_set(*primitive.attributes, "JOINTS_0", joint);
        table_set(*primitive.attributes, "WEIGHTS_0", weight);
        array_add(*list, primitive, primitive);
    }

    d.meshes[0].primitives = list;
    valid(*asset);

    // The buffer itself is over the small budget, so it is cut to what the accessors use.
    limit := 100 * 8 * 8;

    d.buffers[0].byte_length = cast(u32) limit;
    asset.buffers[0].count = limit;
    d.buffer_views = .[d.buffer_views[0], d.buffer_views[1]];
    d.buffer_views[0].byte_length = 1200;
    d.buffer_views[1].byte_offset = 1200;
    d.buffer_views[1].byte_length = 400;
    for 0..99 asset.buffers[0].data[1200 + it * 4] = 255;

    expect(*asset, "joint and weight sets exceed the buffer budget", "/meshes/0/primitives/16", .{ max_buffer_bytes = limit });
}

keys_and_matrices :: () {
    asset := make_asset();
    d := *asset.document;
    animation := *d.animations[0];
    channel := animation.channels[0];

    animation.samplers = copies(animation.samplers[0], USERS);
    animation.channels = copies(channel, USERS);
    for *animation.channels it.target.node.value = cast(u32) it_index;

    d.nodes = copies(Gltf_Node.{}, USERS);
    d.skins = copies(d.skins[0], USERS);

    for *d.skins {
        it.joints = u32.[0];
        it.inverse_bind_matrices = .{ state = .SET, value = 7 };
    }

    valid(*asset);

    // The middle keys of a spline are other keys than those of a line.
    d.accessors[5].count = 3;
    d.accessors[6].count = 9;
    d.nodes = copies(Gltf_Node.{}, 2);
    animation.samplers = .[animation.samplers[0], animation.samplers[0]];
    animation.samplers[0].interpolation = .CUBICSPLINE;
    d.accessors = copies_with_line(d.accessors);
    animation.channels = .[channel, channel];
    animation.channels[1].target.node.value = 1;
    animation.channels[1].sampler = 1;
    animation.samplers[1].input = 9;
    put_float(asset.buffers[0].data + STARTS[4] * ELEMENTS, 3, 2); // the first in-tangent
    expect(*asset, "rotation must be a unit quaternion", "/animations/0/channels/1");
}

// `accessors` and one more: the times for nine keys.
copies_with_line :: (accessors: [] Gltf_Accessor) -> [] Gltf_Accessor {
    result := NewArray(accessors.count + 1, Gltf_Accessor);
    for accessors result[it_index] = it;

    result[accessors.count] = accessors[5];
    result[accessors.count].count = 9;

    return result;
}

trees :: () {
    asset := make_asset();
    d := *asset.document;

    // A chain with a skin of every node, and scenes that all show it.
    d.nodes = copies(Gltf_Node.{}, USERS);

    joints := NewArray(USERS, u32);

    for *joints it.* = cast(u32) it_index;
    for *d.nodes if it_index + 1 < USERS it.children = .{ 1, *joints[it_index + 1] };

    d.skins[0].joints = joints;
    d.scenes = copies(Gltf_Scene.{ nodes = .{ 1, *joints[0] } }, USERS);
    valid(*asset);

    d.skins[0].skeleton.value = 1;
    expect(*asset, "skeleton is not an ancestor of every joint", "/skins/0/skeleton");

    // Two branches: neither covers the other's nodes.
    d.nodes = copies(Gltf_Node.{}, 6);
    d.nodes[0].children = u32.[1, 3];
    d.nodes[1].children = u32.[2];
    d.nodes[3].children = u32.[4];
    d.scenes = .[];
    d.skins[0].joints = u32.[2, 1];
    valid(*asset);
    d.skins[0].joints = u32.[2, 4];
    expect(*asset, "skeleton is not an ancestor of every joint", "/skins/0/skeleton");
    d.skins[0].skeleton.value = 0;
    valid(*asset);

    // The skinned node 5 is a root of its own: a scene with it needs the joints' root 0 too.
    d.nodes[5].mesh = .{ state = .SET, value = 0 };
    d.nodes[5].skin = .{ state = .SET, value = 0 };
    table_set(*d.meshes[0].primitives[0].attributes, "JOINTS_0", 2);
    table_set(*d.meshes[0].primitives[0].attributes, "WEIGHTS_0", 3);
    d.scenes = .[.{ nodes = u32.[0, 5] }, .{ nodes = u32.[0] }];
    valid(*asset);
    d.scenes = .[.{ nodes = u32.[0, 5] }, .{ nodes = u32.[5] }];
    expect(*asset, "skin joint is absent from scene", "/nodes/5/skin");
}

main :: () {
    primitives();
    pairs();
    keys_and_matrices();
    trees();
    print("ok\n");
}

#import "Hash_Table";

//= stdout
//| ok
