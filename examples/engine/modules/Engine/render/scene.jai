// The scene as the GPU sees it: every mesh in one vertex buffer and one index buffer (shaders pull
// vertices themselves), every material in one table, every texture in one of two texture arrays
// (sRGB colour and linear data), and one instance record per drawn submesh. Draws are grouped in
// batches (one per mesh part), so the whole scene draws with one indirect call per batch, whatever
// the materials.

// Per-instance data, as WGSL's `Instance`.
Gpu_Instance :: struct {
    model: [16] float;
    sphere: Vec4; // world-space bounding sphere: center, radius
    material: u32;
    batch: u32;
    flags: u32; // INSTANCE_*
    entity: u32; // entity index, for picking and debugging
}

INSTANCE_CASTS_SHADOWS :: 1;
INSTANCE_DOUBLE_SIDED :: 2;
INSTANCE_SKINNED :: 4;
INSTANCE_BLENDED :: 8; // drawn sorted, after the opaque batches

// One mesh part on the GPU, as WGSL's `Batch`.
Gpu_Batch :: struct {
    index_count: u32;
    first_index: u32;
    base_vertex: s32;
    visible_offset: u32; // where this batch's visible instances start in each view's list
    pad0: u32;
    pad3: u32;
    pad1: u32;
    pad2: u32;
}

// A material in the table, as WGSL's `Material`.
Gpu_Material :: struct {
    base_color: Color;
    emissive: Vec4; // rgb * strength
    params: Vec4; // metallic, roughness, normal scale, occlusion strength
    params2: Vec4; // alpha cutoff, uv scale x, uv scale y, flags (MATERIAL_*)
    textures: [4] u32; // base colour (sRGB), metallic-roughness, normal, occlusion (linear)
    textures2: [4] u32; // emissive (sRGB), unused...
}

MATERIAL_UNLIT :: 1;
MATERIAL_DOUBLE_SIDED :: 2;
NO_TEXTURE :: 0xFFFF_FFFF;

// Where a mesh lives in the big buffers.
Mesh_Slot :: struct {
    version: u32;
    generation: u32;
    first_vertex: u32;
    vertex_count: u32;
    first_index: u32;
    index_count: u32;
    first_batch: s32;
    batch_count: s32;
    radius: float;
    skinned: bool;
    skin_base: u32; // word of the first skin vertex in the skinning buffer
}

// Where a texture lives in the texture arrays.
Texture_Slot :: struct {
    version: u32;
    generation: u32;
    layer: u32 = NO_TEXTURE;
    srgb: bool;
}

// What `sync_scene` did, for counters and tests.
Scene_Stats :: struct {
    mesh_uploads: s64;
    texture_uploads: s64;
    vertex_bytes: s64;
    index_bytes: s64;
    instances: s64;
    batches: s64;
    rebuilds: s64; // the big buffers were repacked
    skinned_instances: s64; // instances drawn with a joint palette this frame
    palette_joints: s64; // joint matrices uploaded this frame
}

Gpu_Scene :: struct {
    vertices: [..] Vertex; // CPU copies, so the GPU buffers can be repacked
    indices: [..] u32;
    meshes: [..] Mesh_Slot; // by mesh handle index
    batch_meshes: [..] s32; // mesh slot of each batch
    batches: [..] Gpu_Batch;
    instances: [..] Gpu_Instance; // this frame, built in frame memory then copied here
    blended: [..] s32; // instances drawn back to front, one by one
    batch_counts: [..] u32; // instances per batch this frame
    batch_two_sided: [..] bool; // any instance of the batch has a double-sided material
    materials: [..] Gpu_Material;
    textures: [..] Texture_Slot;

    // Skinning, one buffer of words: the skin vertices of every skinned mesh (3 words each:
    // joints as four u16, weights as four unorm8), then this frame's joint palettes (16 floats
    // per joint), then a table with two words per instance (`skin_table` says where): its
    // palette's first word, and where its mesh's skin vertex 0 would be for vertex index 0.
    skin: [..] u32;
    skin_static: s64; // words of skin vertices, rebuilt only when meshes change
    skin_table: u32 = NO_TEXTURE;
    instance_palettes: [..] u32; // two words by instance, this frame
    skin_buffer: Gpu_Buffer;
    skin_uploaded_static: s64 = -1; // the mesh rebuild whose skin vertices are on the GPU
    srgb_layers: s32;
    linear_layers: s32;

    vertex_buffer: Gpu_Buffer;
    index_buffer: Gpu_Buffer;
    instance_buffer: Gpu_Buffer;
    batch_buffer: Gpu_Buffer;
    material_buffer: Gpu_Buffer;
    srgb_array: Gpu_Texture;
    linear_array: Gpu_Texture;
    layer_size: s32 = 256;
    layer_mips: s32;
    textures_dirty: bool;
    geometry_dirty: bool;
    bounds: Aabb3; // of everything drawn this frame
    static_bounds: Aabb3;
    stats: Scene_Stats;
}

// Makes the GPU objects. `layer_size` is the side of each texture array layer: textures are
// resampled to it.
init :: (scene: *Gpu_Scene, gpu: *Gpu_Device, layer_size: s32 = 256) {
    scene.layer_size = layer_size;
    scene.layer_mips = 1;
    size := layer_size;
    while size > 1 {
        size /= 2;
        scene.layer_mips += 1;
    }

    // Layer 0 of each array is white: shaders sample it for missing textures.
    scene.srgb_layers = 1;
    scene.linear_layers = 1;
    grow_arrays(scene, gpu, 4, 4);
}

// Releases the GPU objects and CPU copies.
free :: (scene: *Gpu_Scene) {
    release(*scene.vertex_buffer);
    release(*scene.index_buffer);
    release(*scene.instance_buffer);
    release(*scene.batch_buffer);
    release(*scene.material_buffer);
    release(*scene.skin_buffer);
    array_free(scene.skin);
    array_free(scene.instance_palettes);
    release(*scene.srgb_array);
    release(*scene.linear_array);
    array_free(scene.vertices);
    array_free(scene.indices);
    array_free(scene.meshes);
    array_free(scene.batch_meshes);
    array_free(scene.batches);
    array_free(scene.instances);
    array_free(scene.blended);
    array_free(scene.batch_counts);
    array_free(scene.batch_two_sided);
    array_free(scene.materials);
    array_free(scene.textures);
}

// Brings meshes, textures and materials up to date with the assets, and gathers this frame's
// instances from the world. `eye` orders blended instances back to front.
sync_scene :: (scene: *Gpu_Scene, gpu: *Gpu_Device, game: *Game, eye: Vec3) {
    profile_zone("sync scene");

    sync_textures(scene, gpu, *game.assets);
    sync_meshes(scene, *game.assets);
    sync_materials(scene, gpu, *game.assets);

    if scene.geometry_dirty {
        upload(gpu, *scene.vertex_buffer, scene.vertices, .Storage, "vertices");
        upload(gpu, *scene.index_buffer, scene.indices, .Index | .Storage, "indices");
        scene.geometry_dirty = false;
    }

    gather_instances(scene, game, eye);
    upload_skinning(scene, gpu);
    upload(gpu, *scene.instance_buffer, scene.instances, .Storage, "instances");
    upload(gpu, *scene.batch_buffer, scene.batches, .Storage, "batches");
}

// The mesh slot of a handle, if it is uploaded.
mesh_slot :: (scene: *Gpu_Scene, h: Mesh_Handle) -> *Mesh_Slot {
    if h.index >= cast(u32) scene.meshes.count return null;
    slot := *scene.meshes[h.index];
    if slot.generation != h.generation || slot.batch_count == 0 return null;

    return slot;
}

// The array layer of a texture, or NO_TEXTURE.
texture_layer :: (scene: *Gpu_Scene, h: Texture_Handle) -> u32 {
    if !is_valid(h) || h.index >= cast(u32) scene.textures.count return NO_TEXTURE;
    slot := scene.textures[h.index];
    if slot.generation != h.generation return NO_TEXTURE;

    return slot.layer;
}

#scope_file

sync_meshes :: (scene: *Gpu_Scene, assets: *Assets) {
    pool := *assets.meshes;
    if scene.meshes.count < pool.items.count array_resize(*scene.meshes, pool.items.count);

    changed := false;

    for i: 0..pool.items.count - 1 {
        slot := *scene.meshes[i];
        generation := pool.generations[i];
        live := generation != 0 && !is_free(pool, cast(u32) i);

        if !live {
            if slot.batch_count changed = true;
            slot.* = .{};
            continue;
        }

        if slot.generation == generation && slot.version == pool.versions[i] && slot.batch_count continue;

        changed = true;
    }

    if !changed return;

    // Repack everything: simple, and meshes change rarely (loads and hot reloads).
    array_reset_keeping_memory(*scene.vertices);
    array_reset_keeping_memory(*scene.indices);
    array_reset_keeping_memory(*scene.batches);
    array_reset_keeping_memory(*scene.batch_meshes);
    array_reset_keeping_memory(*scene.skin);

    for i: 0..pool.items.count - 1 {
        slot := *scene.meshes[i];
        generation := pool.generations[i];

        if generation == 0 || is_free(pool, cast(u32) i) continue;

        mesh := *pool.items[i];
        if !mesh.vertices.count || !mesh.indices.count continue;

        slot.generation = generation;
        slot.version = pool.versions[i];
        slot.first_vertex = cast(u32) scene.vertices.count;
        slot.vertex_count = cast(u32) mesh.vertices.count;
        slot.first_index = cast(u32) scene.indices.count;
        slot.index_count = cast(u32) mesh.indices.count;
        slot.radius = mesh.radius;
        slot.skinned = mesh.skin.count == mesh.vertices.count;
        slot.skin_base = NO_TEXTURE;
        slot.first_batch = cast(s32) scene.batches.count;

        if slot.skinned {
            slot.skin_base = cast(u32) scene.skin.count;
            for mesh.skin pack_skin_vertex(*scene.skin, it);
        }

        array_add(*scene.vertices, ..mesh.vertices);
        array_add(*scene.indices, ..mesh.indices);

        if mesh.submeshes.count {
            for mesh.submeshes add_batch(scene, cast(s32) i, slot.first_index + it.first_index, it.index_count, slot.first_vertex);
        } else {
            add_batch(scene, cast(s32) i, slot.first_index, slot.index_count, slot.first_vertex);
        }

        slot.batch_count = cast(s32) scene.batches.count - slot.first_batch;
        scene.stats.mesh_uploads += 1;
    }

    scene.skin_static = scene.skin.count;
    scene.stats.vertex_bytes = scene.vertices.count * size_of(Vertex) + scene.skin.count * size_of(u32);
    scene.stats.index_bytes = scene.indices.count * size_of(u32);
    scene.stats.rebuilds += 1;
    scene.geometry_dirty = true;
}

add_batch :: (scene: *Gpu_Scene, mesh: s32, first_index: u32, index_count: u32, base_vertex: u32) {
    b: Gpu_Batch;
    b.index_count = index_count;
    b.first_index = first_index;
    b.base_vertex = cast(s32) base_vertex;
    array_add(*scene.batches, b);
    array_add(*scene.batch_meshes, mesh);
}

sync_materials :: (scene: *Gpu_Scene, gpu: *Gpu_Device, assets: *Assets) {
    pool := *assets.materials;

    array_resize(*scene.materials, max(pool.items.count, 1), initialize = false);

    // Slot 0 doubles as the default material when a handle is stale.
    for i: 0..scene.materials.count - 1 {
        m := Material.{};
        if i < pool.items.count && pool.generations[i] != 0 && !is_free(pool, cast(u32) i) m = pool.items[i];

        g := *scene.materials[i];
        g.base_color = m.base_color;
        g.emissive = .{ m.emissive.r * m.emissive_strength, m.emissive.g * m.emissive_strength, m.emissive.b * m.emissive_strength, 0 };
        g.params = .{ m.metallic, max(m.roughness, 0.02), m.normal_scale, m.occlusion_strength };

        flags: u32;
        if m.unlit flags |= MATERIAL_UNLIT;
        if m.double_sided flags |= MATERIAL_DOUBLE_SIDED;

        g.params2 = .{ ifx m.alpha_mode == .MASK then m.alpha_cutoff else 0, m.uv_scale.x, m.uv_scale.y, cast(float) flags };
        g.textures = .[texture_layer(scene, m.base_color_texture), texture_layer(scene, m.metallic_roughness_texture), texture_layer(scene, m.normal_texture), texture_layer(scene, m.occlusion_texture)];
        g.textures2 = .[texture_layer(scene, m.emissive_texture), NO_TEXTURE, NO_TEXTURE, NO_TEXTURE];
    }

    upload(gpu, *scene.material_buffer, scene.materials, .Storage, "materials");
}

sync_textures :: (scene: *Gpu_Scene, gpu: *Gpu_Device, assets: *Assets) {
    pool := *assets.textures;
    if scene.textures.count < pool.items.count array_resize(*scene.textures, pool.items.count);

    for i: 0..pool.items.count - 1 {
        slot := *scene.textures[i];
        generation := pool.generations[i];

        if generation == 0 || is_free(pool, cast(u32) i) {
            slot.* = .{};
            continue;
        }

        texture := *pool.items[i];

        if slot.generation == generation && slot.version == pool.versions[i] && slot.layer != NO_TEXTURE continue;
        if texture.width <= 0 || texture.height <= 0 || !texture.pixels.count continue;

        srgb := texture.format == .RGBA8_SRGB;
        if slot.generation != generation || slot.layer == NO_TEXTURE || slot.srgb != srgb {
            // A new layer. Layers of removed textures are not reused, which is fine for the
            // number of textures a small game has; `layer_capacity` grows as needed.
            if srgb {
                slot.layer = cast(u32) scene.srgb_layers;
                scene.srgb_layers += 1;
            } else {
                slot.layer = cast(u32) scene.linear_layers;
                scene.linear_layers += 1;
            }
        }

        slot.generation = generation;
        slot.version = pool.versions[i];
        slot.srgb = srgb;

        if scene.srgb_layers > scene.srgb_array.layers || scene.linear_layers > scene.linear_array.layers {
            grow_arrays(scene, gpu, max(scene.srgb_array.layers, next_layers(scene.srgb_layers)), max(scene.linear_array.layers, next_layers(scene.linear_layers)));
            // Growing recreated the arrays: every texture must be uploaded again.
            for *scene.textures it.version = 0;

            slot.version = pool.versions[i];
            reupload_all(scene, gpu, assets);

            return;
        }

        upload_layer(scene, gpu, texture, slot);
    }
}

next_layers :: (needed: s32) -> s32 {
    layers: s32 = 4;
    while layers < needed layers *= 2;
    return layers;
}

reupload_all :: (scene: *Gpu_Scene, gpu: *Gpu_Device, assets: *Assets) {
    pool := *assets.textures;

    for i: 0..pool.items.count - 1 {
        slot := *scene.textures[i];
        if slot.layer == NO_TEXTURE || slot.generation != pool.generations[i] continue;

        slot.version = pool.versions[i];
        upload_layer(scene, gpu, *pool.items[i], slot);
    }
}

grow_arrays :: (scene: *Gpu_Scene, gpu: *Gpu_Device, srgb_layers: s32, linear_layers: s32) {
    release(*scene.srgb_array);
    release(*scene.linear_array);

    usage := WGPUTextureUsage.TextureBinding | .CopyDst;

    scene.srgb_array = create_texture(gpu, scene.layer_size, scene.layer_size, .RGBA8UnormSrgb, usage, srgb_layers, scene.layer_mips, "srgb textures", array_view = true);
    scene.linear_array = create_texture(gpu, scene.layer_size, scene.layer_size, .RGBA8Unorm, usage, linear_layers, scene.layer_mips, "linear textures", array_view = true);
    scene.textures_dirty = true;

    // Layer 0 is the white fallback.
    white := NewArray(scene.layer_size * scene.layer_size * 4, u8,, temp);

    memset(white.data, 255, white.count);
    write_mips(scene, gpu, *scene.srgb_array, white, 0);
    write_mips(scene, gpu, *scene.linear_array, white, 0);
}

// Resamples a texture to the layer size and uploads it with its mips.
upload_layer :: (scene: *Gpu_Scene, gpu: *Gpu_Device, texture: *Texture, slot: *Texture_Slot) {
    size := scene.layer_size;
    rgba := NewArray(size * size * 4, u8,, temp);

    channels := ifx texture.format == .R8 then 1 else 4;
    is_half := texture.format == .RGBA16F;

    if is_half channels = 4;

    for y: 0..size - 1 {
        v := (y + 0.5) / size * texture.height - 0.5;

        for x: 0..size - 1 {
            u := (x + 0.5) / size * texture.width - 0.5;

            for c: 0..3 {
                value: float;

                if c < channels || channels == 1 {
                    value = bilinear(texture, u, v, ifx channels == 1 then 0 else c, channels, is_half);
                    if channels == 1 && c == 3 value = 255;
                } else {
                    value = 255;
                }

                rgba[(y * size + x) * 4 + c] = cast(u8) clamp(value + 0.5, 0, 255);
            }
        }
    }

    target := ifx slot.srgb then *scene.srgb_array else *scene.linear_array;

    write_mips(scene, gpu, target, rgba, cast(s32) slot.layer);
    scene.stats.texture_uploads += 1;
    scene.textures_dirty = true;
}

bilinear :: (texture: *Texture, u: float, v: float, c: s64, channels: s64, is_half: bool) -> float {
    w := texture.width;
    h := texture.height;

    fetch :: (x: s64, y: s64) -> float #expand {
        if texture.repeat {
            x = ((x % w) + w) % w;
            y = ((y % h) + h) % h;
        } else {
            x = clamp(x, 0, w - 1);
            y = clamp(y, 0, h - 1);
        }

        if is_half {
            bits := (cast(*u16) texture.pixels.data)[(y * w + x) * 4 + c];
            return clamp(Pack.to_float(Pack.Half.{ bits }), 0, 1) * 255;
        }

        return cast(float) texture.pixels[(y * w + x) * channels + c];
    }

    if texture.nearest return fetch(cast(s64) floor(u + 0.5), cast(s64) floor(v + 0.5));

    x0 := cast(s64) floor(u);
    y0 := cast(s64) floor(v);
    fx := u - x0;
    fy := v - y0;

    a := fetch(x0, y0) * (1 - fx) + fetch(x0 + 1, y0) * fx;
    b := fetch(x0, y0 + 1) * (1 - fx) + fetch(x0 + 1, y0 + 1) * fx;

    return a * (1 - fy) + b * fy;
}

// Uploads a layer and box-filters its mips on the CPU. sRGB layers are filtered in linear space.
write_mips :: (scene: *Gpu_Scene, gpu: *Gpu_Device, target: *Gpu_Texture, pixels: [] u8, layer: s32) {
    size := scene.layer_size;
    srgb := target.format == .RGBA8UnormSrgb;
    level := pixels;

    for mip: 0..scene.layer_mips - 1 {
        write_texture(gpu, target, level.data, size, size, 4, layer, mip);
        if size == 1 break;

        half := size / 2;
        next := NewArray(half * half * 4, u8,, temp);

        for y: 0..half - 1 {
            for x: 0..half - 1 {
                for c: 0..3 {
                    sum: float;

                    for dy: 0..1 {
                        for dx: 0..1 {
                            value := Pack.unpack_unorm8(level[((y * 2 + dy) * size + x * 2 + dx) * 4 + c]);
                            if srgb && c < 3 value = srgb_to_linear(value);
                            sum += value;
                        }
                    }

                    sum *= 0.25;
                    if srgb && c < 3 sum = linear_to_srgb(sum);

                    next[(y * half + x) * 4 + c] = Pack.pack_unorm8(sum);
                }
            }
        }

        level = next;
        size = half;
    }
}

srgb_to_linear :: (c: float) -> float {
    if c <= 0.04045 return c / 12.92;
    return pow((c + 0.055) / 1.055, 2.4);
}

linear_to_srgb :: (c: float) -> float {
    if c <= 0.0031308 return c * 12.92;
    return 1.055 * pow(c, 1 / 2.4) - 0.055;
}

gather_instances :: (scene: *Gpu_Scene, game: *Game, eye: Vec3) {
    profile_zone("gather instances");

    array_reset_keeping_memory(*scene.instances);
    array_reset_keeping_memory(*scene.blended);
    array_reset_keeping_memory(*scene.instance_palettes);
    scene.skin.count = scene.skin_static;
    scene.skin_table = NO_TEXTURE;
    scene.stats.skinned_instances = 0;
    scene.stats.palette_joints = 0;
    array_resize(*scene.batch_counts, scene.batches.count, initialize = false);
    array_resize(*scene.batch_two_sided, scene.batches.count, initialize = false);
    for *scene.batch_counts it.* = 0;
    for *scene.batch_two_sided it.* = false;

    bounds: Aabb3;
    q := query(*game.world, .[World_Matrix, Mesh_Renderer]);

    for view: q {
        matrices := column(view, World_Matrix);
        renderers := column(view, Mesh_Renderer);
        ids := entities(view);

        for r, i: renderers {
            if !r.visible continue;

            slot := mesh_slot(scene, r.mesh);
            if !slot continue;

            world := *matrices[i];
            scale := world.transform.scale;
            largest := max(abs(scale.x), max(abs(scale.y), abs(scale.z)));
            center := world.transform.position;
            radius := slot.radius * largest;

            // An animated pose can reach past the bind pose's bounds: cull a skinned mesh with room.
            palette_word: u32 = NO_TEXTURE;

            if slot.skinned {
                palette := skin_palette(game, ids[i]);
                if palette.count {
                    palette_word = add_palette(scene, palette);
                    radius *= SKINNED_BOUNDS_SCALE;
                }
            }

            bounds = merge(bounds, from_center_half_extents(Aabb3, center, .{ radius, radius, radius }));

            for b: 0..slot.batch_count - 1 {
                batch := slot.first_batch + b;
                material := resolve_material(game, r.material, r.mesh, b);

                instance: Gpu_Instance;
                instance.model = world.matrix.e;
                instance.sphere = .{ center.x, center.y, center.z, radius };
                instance.material = material;
                instance.batch = cast(u32) batch;
                instance.entity = ids[i].index;

                m := *scene.materials[material];
                double_sided := (cast(u32) m.params2.w) & MATERIAL_DOUBLE_SIDED;

                if r.cast_shadows instance.flags |= INSTANCE_CASTS_SHADOWS;

                if double_sided {
                    instance.flags |= INSTANCE_DOUBLE_SIDED;
                    scene.batch_two_sided[batch] = true;
                }

                if palette_word != NO_TEXTURE {
                    instance.flags |= INSTANCE_SKINNED;
                    scene.stats.skinned_instances += 1;
                }

                // Blended instances are drawn one by one, sorted, not through the batches.
                if material_blends(game, material) {
                    instance.flags |= INSTANCE_BLENDED;
                    array_add(*scene.blended, cast(s32) scene.instances.count);
                } else {
                    scene.batch_counts[batch] += 1;
                }

                array_add(*scene.instances, instance);
                array_add(*scene.instance_palettes, palette_word);
                array_add(*scene.instance_palettes, cast,no_check(u32) (cast(s64) slot.skin_base - cast(s64) slot.first_vertex * 3));
            }
        }

        count(.ENTITIES_UPDATED, renderers.count);
    }

    // Each batch's visible list starts where the previous one's ends.
    offset: u32;

    for *scene.batches {
        it.visible_offset = offset;
        offset += scene.batch_counts[it_index];
    }

    // The palette table, by instance, after the palettes.
    if scene.stats.skinned_instances {
        scene.skin_table = cast(u32) scene.skin.count;
        array_add(*scene.skin, ..scene.instance_palettes);
    }

    // Blended instances: back to front.
    sort_blended(scene, eye);

    scene.bounds = bounds;
    scene.stats.instances = scene.instances.count;
    scene.stats.batches = scene.batches.count;
    count(.INSTANCES, scene.instances.count);
}

// How much farther than its bind-pose bounds a skinned mesh may reach when animated.
SKINNED_BOUNDS_SCALE :: 1.5;

// Packs one skin vertex into three words: joints 0-1, joints 2-3, weights as unorm8 (rounded so
// they still sum to one).
pack_skin_vertex :: (out: *[..] u32, s: Skin_Vertex) {
    array_add(out, cast(u32) s.joints[0] | ((cast(u32) s.joints[1]) << 16));
    array_add(out, cast(u32) s.joints[2] | ((cast(u32) s.joints[3]) << 16));

    total := s.weights.x + s.weights.y + s.weights.z + s.weights.w;
    scale := ifx total > 0 then 255 / total else 0;
    w: [4] u32;
    sum: u32;

    for k: 0..3 {
        w[k] = cast(u32) clamp(s.weights.e[k] * scale + 0.5, 0, 255);
        sum += w[k];
    }

    // Give rounding's remainder to the heaviest joint, so weights sum to exactly 255.
    heaviest := 0;
    for k: 1..3 if w[k] > w[heaviest] heaviest = k;
    if total > 0 w[heaviest] = cast(u32) clamp(cast(s64) w[heaviest] + 255 - cast(s64) sum, 0, 255);

    array_add(out, w[0] | (w[1] << 8) | (w[2] << 16) | (w[3] << 24));
}

// Appends a joint palette as GPU matrices; returns the word where it starts.
add_palette :: (scene: *Gpu_Scene, palette: [] Mat4) -> u32 {
    first := cast(u32) scene.skin.count;

    array_resize(*scene.skin, scene.skin.count + palette.count * 16, initialize = false);

    floats: [] float;
    floats.data = cast(*float) *scene.skin[first];
    floats.count = palette.count * 16;
    write_palette_gpu(floats, palette);

    scene.stats.palette_joints += palette.count;

    return first;
}

// Uploads the skinning words: the skin vertices only when meshes changed, the palettes and table
// every frame there are skinned instances.
upload_skinning :: (scene: *Gpu_Scene, gpu: *Gpu_Device) {
    if !scene.skin.count array_add(*scene.skin, 0); // a binding cannot be empty

    bytes := cast(u64) (scene.skin.count * size_of(u32));
    grew := ensure(gpu, *scene.skin_buffer, bytes, .Storage, "skinning");
    first: s64 = ifx grew || scene.skin_uploaded_static != scene.stats.rebuilds then 0 else scene.skin_static;

    scene.skin_uploaded_static = scene.stats.rebuilds;

    words := scene.skin.count - first;
    if words <= 0 return;

    wgpuQueueWriteBuffer(gpu.queue, scene.skin_buffer.buffer, cast(u64) first * 4, *scene.skin[first], cast(Native_Size) words * 4);
    note_write(gpu, scene.skin_buffer.buffer, cast(u64) first * 4, *scene.skin[first], cast(u64) words * 4);
    count(.BUFFER_UPLOAD_BYTES, words * 4);
}

sort_blended :: (scene: *Gpu_Scene, eye: Vec3) {
    // Insertion sort: blended instances are few, and the order is nearly the same every frame.
    distance :: (scene: *Gpu_Scene, index: s32, eye: Vec3) -> float {
        s := scene.instances[index].sphere;
        d := Vec3.{ s.x, s.y, s.z } - eye;
        return dot(d, d);
    }

    for i: 1..scene.blended.count - 1 {
        value := scene.blended[i];
        key := distance(scene, value, eye);
        j := i - 1;

        while j >= 0 && distance(scene, scene.blended[j], eye) < key {
            scene.blended[j + 1] = scene.blended[j];
            j -= 1;
        }

        scene.blended[j + 1] = value;
    }
}

// The material index a draw uses: its own material, else the submesh's; 0 when neither exists.
resolve_material :: (game: *Game, material: Material_Handle, mesh_handle: Mesh_Handle, submesh: s32) -> u32 {
    chosen := material;

    if !is_valid(chosen) {
        mesh := get(*game.assets.meshes, mesh_handle);
        if mesh && submesh < mesh.submeshes.count chosen = mesh.submeshes[submesh].material;
    }

    if !get(*game.assets.materials, chosen) return 0;

    return chosen.index;
}

// Whether the material at `index` is alpha blended.
material_blends :: (game: *Game, index: u32) -> bool {
    pool := *game.assets.materials;
    if index >= cast(u32) pool.items.count return false;

    return pool.items[index].alpha_mode == .BLEND;
}
