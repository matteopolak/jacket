// Assets: meshes, textures, materials, audio clips and animation data, kept in pools and named by
// generational handles.
//
// A handle is two numbers, so components that name assets stay plain data that copies, saves and
// replicates without pointers. An asset loaded from a file remembers the path and the file's time;
// `poll_hot_reload` reloads it in place when the file changes, bumping its `version`, and
// everything that names it by handle sees the new data (the renderer re-uploads on a version
// change).

// A handle to an asset of type `T`. The zero value is "none".
//
// ```jai
// h: Mesh_Handle;
// assert(!is_valid(h));
// ```
Handle :: struct(T: Type) {
    index: u32;
    generation: u32;
}

// Whether the handle names something at all (it may still be stale; `get` says).
is_valid :: inline (h: Handle($T)) -> bool {
    return h.generation != 0;
}

operator == :: (a: Handle($T), b: Handle(T)) -> bool {
    return a.index == b.index && a.generation == b.generation;
}

Mesh_Handle :: Handle(Mesh);
Texture_Handle :: Handle(Texture);
Material_Handle :: Handle(Material);
Audio_Handle :: Handle(Audio_Clip);

// What every pool keeps about its slots, whatever it holds: the part of a `Pool` that code working
// through the asset type table uses (see asset_types.jai).
Pool_Base :: struct {
    generations: [..] u32;
    names: [..] string;
    sources: [..] Asset_Source;
    versions: [..] u32;
    alive: [..] bool;
    missing: [..] bool; // named by a loaded scene but not there (see `reserve_missing`)
    free_slots: [..] u32;
    live: s64;
}

// A pool of assets of one type, with names, file sources and versions.
Pool :: struct(T: Type) {
    using #as base: Pool_Base;
    items: [..] T;
}

// Where a file-backed asset came from, for hot reload.
Asset_Source :: struct {
    path: string;
    modified: Apollo_Time;
}

// Adds an asset and returns its handle.
//
// ```jai
// pool: Pool(int);
// defer free(*pool);
// h := add(*pool, 42, "answer");
// assert(get(*pool, h).* == 42);
// assert(find(*pool, "answer") == h);
// ```
add :: (pool: *Pool($T), item: T, name: string = "") -> Handle(T) {
    index: u32;
    waiting := find_missing(pool, name);

    if waiting >= 0 {
        // A scene already names this asset: fill its slot, so the handles loaded from it work.
        index = cast(u32) waiting;
        pool.items[index] = item;
        pool.sources[index] = .{};
        arrived(pool, index);

        return .{ index, pool.generations[index] };
    }

    if pool.free_slots.count {
        index = pop(*pool.free_slots);
        pool.items[index] = item;
        pool.names[index] = intern(name);
        pool.sources[index] = .{};
        pool.versions[index] += 1;
        pool.alive[index] = true;
    } else {
        index = cast(u32) pool.items.count;
        array_add(*pool.items, item);
        array_add(*pool.generations, 0);
        array_add(*pool.names, intern(name));
        array_add(*pool.sources, .{});
        array_add(*pool.versions, 1);
        array_add(*pool.alive, true);
        array_add(*pool.missing, false);
    }

    pool.generations[index] += 1;
    if pool.generations[index] == 0 pool.generations[index] = 1;

    pool.live += 1;

    return .{ index, pool.generations[index] };
}

// Marks the slot `reserve_missing` made as holding its asset, once the item is in place.
arrived :: (pool: *Pool_Base, index: u32) {
    pool.versions[index] += 1;
    pool.alive[index] = true;
    pool.missing[index] = false;
    pool.live += 1;
}

// A handle that keeps an asset's name while the asset is not there, so a scene that names it can be
// saved again without losing the reference. `get` returns null for it, `name_of` returns the name,
// and `add` with that name fills the slot. Asking twice for a name gives the same handle.
//
// ```jai
// pool: Pool(int);
// defer free(*pool);
// h := reserve_missing(*pool, "later");
// assert(is_valid(h) && get(*pool, h) == null && is_missing(*pool, h));
// assert(add(*pool, 3, "later") == h && get(*pool, h).* == 3);
// ```
reserve_missing :: (pool: *Pool($T), name: string) -> Handle(T) {
    existing := find_missing(pool, name);
    if existing >= 0 return .{ cast(u32) existing, pool.generations[existing] };

    h := add(pool, T.{}, name);

    pool.alive[h.index] = false;
    pool.missing[h.index] = true;
    pool.live -= 1;

    return h;
}

// Whether the handle names an asset that is waited for (see `reserve_missing`).
is_missing :: (pool: *Pool_Base, h: Handle($T)) -> bool {
    return h.index < cast(u32) pool.missing.count && pool.generations[h.index] == h.generation && pool.missing[h.index];
}

// The slot waiting for an asset of this name, or -1.
find_missing :: (pool: *Pool_Base, name: string) -> s64 {
    if !name.count return -1;

    for pool.missing if it && pool.names[it_index] == name return it_index;

    return -1;
}

// The asset a handle names, or null if the handle is stale or empty.
get :: (pool: *Pool($T), h: Handle(T)) -> *T {
    if h.generation == 0 || h.index >= cast(u32) pool.items.count return null;
    if pool.generations[h.index] != h.generation || !pool.alive[h.index] return null;

    return *pool.items[h.index];
}

// How many times the asset has changed (reloaded or edited); renderers compare it to what they
// uploaded.
version :: (pool: *Pool($T), h: Handle(T)) -> u32 {
    if !get(pool, h) return 0;
    return pool.versions[h.index];
}

// Marks an asset as changed, so caches built from it are rebuilt.
touch :: (pool: *Pool($T), h: Handle(T)) {
    if get(pool, h) pool.versions[h.index] += 1;
}

// The asset's name ("" if unnamed or stale).
name_of :: (pool: *Pool($T), h: Handle(T)) -> string {
    if !get(pool, h) && !is_missing(pool, h) return "";
    return pool.names[h.index];
}

// The handle of the asset with this name, or an empty handle.
find :: (pool: *Pool($T), name: string) -> Handle(T) {
    for pool.names if it == name && pool.alive[it_index] {
        return .{ cast(u32) it_index, pool.generations[it_index] };
    }

    return .{};
}

// Removes an asset; its handle and every copy of it go stale. What the item owns is released as its
// type was registered to (`register_asset_type`).
//
// ```jai
// assets: Assets;
// defer free(*assets);
// h := add_mesh(*assets, make_box());
// remove_asset(*assets.meshes, h);
// assert(get(*assets.meshes, h) == null && assets.meshes.live == 0);
// ```
remove_asset :: (pool: *Pool($T), h: Handle(T)) {
    item := get(pool, h);
    if !item return;

    release_item(pool, item);
    item.* = .{};

    pool.generations[h.index] += 1;
    if pool.generations[h.index] == 0 pool.generations[h.index] = 1;

    pool.alive[h.index] = false;
    array_add(*pool.free_slots, h.index);
    pool.live -= 1;
}

// Releases every live item, then frees the pool.
release_pool :: (pool: *Pool($T)) {
    for *pool.items if pool.alive[it_index] release_item(pool, it);
    free(pool);
}

// Frees what one item of a pool owns, with the `release` its asset type was registered with.
release_item :: (pool: *Pool($T), item: *T) {
    type := asset_type(T);
    assert(type != null, "% is not a registered asset type: call register_asset_type first", T);

    if type.release_proc then (cast((asset: *T)) type.release_proc)(item);
}

// Every live handle of the pool, in slot order.
handles :: (pool: *Pool($T)) -> [..] Handle(T) {
    result: [..] Handle(T);
    result.allocator = temp;

    for pool.generations if pool.alive[it_index] array_add(*result, .{ cast(u32) it_index, it });

    return result;
}

// Releases the pool's arrays (not what the items own).
free :: (pool: *Pool($T)) {
    array_free(pool.items);
    array_free(pool.generations);
    array_free(pool.names);
    array_free(pool.sources);
    array_free(pool.versions);
    array_free(pool.alive);
    array_free(pool.missing);
    array_free(pool.free_slots);
    pool.* = .{};
}

// Whether a slot holds no asset (never used, or removed).
is_free :: (pool: *Pool($T), index: u32) -> bool {
    return index >= cast(u32) pool.alive.count || !pool.alive[index];
}

// One vertex as the renderer uploads it: 48 bytes.
Vertex :: struct {
    position: Vec3;
    normal: Vec3;
    uv: Vec2;
    tangent: Vec4; // xyz and handedness in w
}

// Skinning data per vertex, in a separate stream so static meshes do not pay for it.
Skin_Vertex :: struct {
    joints: [4] u16;
    weights: Vec4;
}

// A range of a mesh's indices drawn with one material.
Submesh :: struct {
    first_index: u32;
    index_count: u32;
    material: Material_Handle;
}

// Geometry on the CPU. The renderer uploads it once per version.
Mesh :: struct {
    vertices: [..] Vertex;
    skin: [..] Skin_Vertex; // empty unless skinned
    indices: [..] u32;
    submeshes: [..] Submesh; // empty: the whole mesh, one material
    bounds: Aabb3;
    radius: float; // of the bounding sphere around the origin
}

// Releases a mesh's arrays.
release_asset :: (mesh: *Mesh) {
    array_free(mesh.vertices);
    array_free(mesh.skin);
    array_free(mesh.indices);
    array_free(mesh.submeshes);
}

// Recomputes the bounding box and sphere from the vertices.
compute_bounds :: (mesh: *Mesh) {
    box: Aabb3;
    r2 := 0.0;

    for mesh.vertices {
        box = merge(box, it.position);
        r2 = max(r2, length_squared(it.position));
    }

    mesh.bounds = box;
    mesh.radius = sqrt(r2);
}

// Fills in tangents from positions, normals and uvs (per triangle, averaged per vertex).
compute_tangents :: (mesh: *Mesh) {
    tangents := NewArray(mesh.vertices.count, Vec3,, temp);
    bitangents := NewArray(mesh.vertices.count, Vec3,, temp);

    i := 0;

    while i + 2 < mesh.indices.count {
        a := mesh.indices[i];
        b := mesh.indices[i + 1];
        c := mesh.indices[i + 2];
        va := mesh.vertices[a];
        vb := mesh.vertices[b];
        vc := mesh.vertices[c];
        e1 := vb.position - va.position;
        e2 := vc.position - va.position;
        d1 := vb.uv - va.uv;
        d2 := vc.uv - va.uv;
        det := d1.x * d2.y - d2.x * d1.y;
        r := ifx abs(det) > 0.0000001 then 1 / det else 1.0;
        t := (e1 * d2.y - e2 * d1.y) * r;
        bt := (e2 * d1.x - e1 * d2.x) * r;

        tangents[a] += t;
        tangents[b] += t;
        tangents[c] += t;
        bitangents[a] += bt;
        bitangents[b] += bt;
        bitangents[c] += bt;
        i += 3;
    }

    for *mesh.vertices {
        n := it.normal;
        t := tangents[it_index];
        t = t - n * dot(n, t);

        if length_squared(t) < 0.0000001 {
            t = cross(n, ifx abs(n.y) < 0.99 then Vec3.{ 0, 1, 0 } else Vec3.{ 1, 0, 0 });
        }

        t = normalize_or_zero(t);
        w := ifx dot(cross(n, t), bitangents[it_index]) < 0 then -1.0 else 1.0;

        it.tangent = .{ t.x, t.y, t.z, w };
    }
}

// Pixel formats the engine keeps textures in.
Texture_Format :: enum u8 {
    RGBA8_SRGB; // colour
    RGBA8; // data: normals, roughness/metallic
    R8;
    RGBA16F; // HDR
}

// An image on the CPU, with its mip chain built on upload.
Texture :: struct {
    width: s32;
    height: s32;
    format: Texture_Format;
    pixels: [..] u8;
    mipmaps := true;
    repeat := true;
    nearest: bool; // pixel art
}

// Releases a texture's pixels.
release_asset :: (texture: *Texture) {
    array_free(texture.pixels);
}

// How a material treats alpha.
Alpha_Mode :: enum u8 {
    OPAQUE;
    MASK;
    BLEND;
}

// A physically based surface: base colour, metallic and roughness, normal map, occlusion and
// emission, each with an optional texture.
Material :: struct {
    base_color: Color = .{ 0.8, 0.8, 0.8, 1 };
    metallic: float = 0; @Range(0,1)
    roughness: float = 0.5; @Range(0.02,1)
    emissive: Color = .{ 0, 0, 0, 1 };
    emissive_strength: float = 1; @Range(0,50)
    normal_scale: float = 1; @Range(0,2)
    occlusion_strength: float = 1; @Range(0,1)
    alpha_cutoff: float = 0.5; @Range(0,1)
    alpha_mode: Alpha_Mode;
    double_sided: bool;
    unlit: bool;
    uv_scale: Vec2 = .{ 1, 1 };
    base_color_texture: Texture_Handle;
    metallic_roughness_texture: Texture_Handle; // g: roughness, b: metallic
    normal_texture: Texture_Handle;
    occlusion_texture: Texture_Handle;
    emissive_texture: Texture_Handle;
}

// Materials own nothing: their textures are assets of their own.
release_asset :: (material: *Material) {}

// Sound samples: float32, interleaved by channel.
Audio_Clip :: struct {
    samples: [..] float32;
    channels: s32 = 1;
    sample_rate: s32 = 48000;
}

// Releases a clip's samples.
release_asset :: (clip: *Audio_Clip) {
    array_free(clip.samples);
}

// How long a clip plays, in seconds.
duration :: (clip: *Audio_Clip) -> float {
    if clip.channels <= 0 || clip.sample_rate <= 0 return 0;
    // Samples are interleaved, so this division is exact: one entry per channel per frame.
    frames := clip.samples.count / clip.channels;
    return cast(float) frames / clip.sample_rate;
}

// Every asset pool of a game. `asset_pool` finds the pool of any registered type.
Assets :: struct {
    meshes: Pool(Mesh);
    textures: Pool(Texture);
    materials: Pool(Material);
    clips: Pool(Audio_Clip);
    prefabs: Pool(Prefab);
    property_clips: Pool(Property_Clip);
    skeletons: Pool(Skeleton);
    animation_clips: Pool(Animation_Clip);
    graphs: Pool(Animation_Graph);
    others: [..] *Pool_Base; // pools of types the game registered, by the type's index
    root: string = "."; // where relative asset paths are found
    reload_checks: s64; // how many file times were looked at
    reloads: s64;
}

// Releases every asset.
free :: (assets: *Assets) {
    for asset_types() it.release_pool(assets, it);
    array_free(assets.others);
}

// Adds a material.
//
// ```jai
// assets: Assets;
// defer free(*assets);
// red := add_material(*assets, .{ base_color = .{ 1, 0, 0, 1 } }, "red");
// assert(get(*assets.materials, red).base_color.x == 1);
// ```
add_material :: (assets: *Assets, material: Material, name: string = "") -> Material_Handle {
    return add(*assets.materials, material, name);
}

// Adds a mesh, computing its bounds.
add_mesh :: (assets: *Assets, mesh: Mesh, name: string = "") -> Mesh_Handle {
    copy := mesh;
    compute_bounds(*copy);
    return add(*assets.meshes, copy, name);
}

// Adds a texture.
add_texture :: (assets: *Assets, texture: Texture, name: string = "") -> Texture_Handle {
    return add(*assets.textures, texture, name);
}

// Adds an audio clip.
add_clip :: (assets: *Assets, clip: Audio_Clip, name: string = "") -> Audio_Handle {
    return add(*assets.clips, clip, name);
}
