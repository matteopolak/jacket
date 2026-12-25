// Small pictures of assets for the asset browser and the inspector, made as the asset's type says
// (see `register_asset_type`): a type with a `picture` draws its own pixels (a texture is shown as
// itself), and one with a `preview` is rendered lit from a three-quarter view (a mesh as itself, a
// material on a sphere). Rendering is done by a preview game of their own (one light, one entity, copies of the assets it needs) through a
// renderer on the UI's GPU, one picture a frame; without a GPU they stay unready and the browser
// shows an icon instead. A picture is redone when its asset's version changes.

THUMBNAIL_SIZE :: 96;

// One asset's picture.
Thumbnail :: struct {
    type: *Asset_Type;
    index: u32;
    generation: u32;
    version: u32; // of the asset the picture shows
    image: Image; // RGBA8, THUMBNAIL_SIZE square; empty until ready
    ready: bool;
    queued: bool;
    serial: u64; // changes whenever the pixels do, for the UI's upload cache
}

// The cache of pictures and what draws them.
Thumbnails :: struct {
    list: [..] Thumbnail;
    queue: [..] s64; // entries of `list` waiting to be drawn, oldest first
    game: *Game; // the preview scene
    renderer: *Engine_Renderer;
    target: Gpu_Texture;
    serial: u64;
    rendered: s64; // pictures drawn by the renderer, for tests and the profiler
}

// The version of the asset an entry shows, and whether there is a picture to make of it.
source_version :: (game: *Game, type: *Asset_Type, index: u32, generation: u32) -> u32, bool {
    if !type.picture && !type.preview return 0, false;

    pool := type.pool(*game.assets, type);
    if !slot_alive(pool, index, generation) return 0, false;

    return pool.versions[index], true;
}

// The picture of an asset: ready, or queued to be drawn. Null for types without pictures and for
// assets that are gone. The pointer is good until the next call.
thumbnail_for :: (ed: *Editor, type: *Asset_Type, index: u32, generation: u32) -> *Thumbnail {
    current, alive := source_version(ed.game, type, index, generation);
    if !alive return null;

    cache := *ed.thumbnails;
    entry: *Thumbnail;

    for *cache.list if it.type == type && it.index == index && it.generation == generation {
        entry = it;
        break;
    }

    if !entry {
        entry = array_add(*cache.list);
        entry.* = .{ type = type, index = index, generation = generation };
    }

    if entry.version != current && !entry.queued {
        entry.version = current;
        entry.queued = true;
        array_add(*cache.queue, entry - cache.list.data);
    }

    return entry;
}

// Draws the oldest queued picture. Returns whether one was drawn.
thumbnail_tick :: (ed: *Editor) -> bool {
    cache := *ed.thumbnails;

    while cache.queue.count {
        slot := cache.queue[0];

        array_ordered_remove_by_index(*cache.queue, 0);

        entry := *cache.list[slot];
        entry.queued = false;

        _, alive := source_version(ed.game, entry.type, entry.index, entry.generation);
        if !alive continue;

        if entry.type.picture {
            if picture_drawn(ed, entry) return true;
            continue;
        }

        if !ed.gpu continue; // no GPU: the browser keeps showing an icon
        if picture_rendered(ed, entry) return true;
    }

    return false;
}

// Releases the pictures and the preview scene.
free :: (cache: *Thumbnails) {
    for *cache.list Basic.free(it.image.pixels.data);

    array_free(cache.list);
    array_free(cache.queue);

    if cache.renderer {
        release(*cache.target);
        destroy_renderer(cache.renderer);
    }

    if cache.game destroy_game(cache.game);

    cache.* = .{};
}

#scope_file

// Makes room for an entry's pixels.
ensure_image :: (entry: *Thumbnail) {
    if entry.image.pixels.count return;

    entry.image.width = THUMBNAIL_SIZE;
    entry.image.height = THUMBNAIL_SIZE;
    entry.image.format = .RGBA8;
    entry.image.pixels = NewArray(THUMBNAIL_SIZE * THUMBNAIL_SIZE * 4, u8);
}

// Marks an entry's pixels as new and ready.
finish :: (cache: *Thumbnails, entry: *Thumbnail) {
    cache.serial += 1;
    entry.serial = cache.serial;
    entry.ready = true;
}

// A picture the asset's type draws itself.
picture_drawn :: (ed: *Editor, entry: *Thumbnail) -> bool {
    pool := entry.type.pool(*ed.game.assets, entry.type);

    ensure_image(entry);

    if !entry.type.picture(pool, entry.type, entry.index, entry.image.pixels, THUMBNAIL_SIZE) return false;

    finish(*ed.thumbnails, entry);

    return true;
}

// Makes the preview scene and its renderer the first time a picture is drawn.
ensure_preview :: (ed: *Editor) -> bool {
    cache := *ed.thumbnails;
    if cache.renderer return true;
    if !ed.gpu return false;

    cache.game = create_game(.{ window = false, threads = 0 });

    // A key light from the upper left and a soft fill from the right.
    spawn_with(*cache.game.world, Transform.{ rotation = quat_look(normalize(Vec3.{ 0.5, -0.8, -0.6 })) }, Light.{ kind = .DIRECTIONAL, intensity = 3.2 }, Editor_Only.{});
    spawn_with(*cache.game.world, Transform.{ position = .{ 3, 1, 2 } }, Light.{ kind = .POINT, intensity = 6, range = 12, color = .{ 0.75, 0.85, 1, 1 } }, Editor_Only.{});

    settings: Render_Settings;
    settings.ssr = false;
    settings.gi = false;
    settings.shadow_size = 512;
    settings.shadow_distance = 8;

    device := borrow_device(ed.gpu.instance, ed.gpu.adapter, ed.gpu.device, ed.gpu.queue);

    cache.renderer = create_renderer(*device, .RGBA8Unorm, settings);
    cache.target = create_texture(*cache.renderer.gpu, THUMBNAIL_SIZE, THUMBNAIL_SIZE, .RGBA8Unorm, .RenderAttachment | .TextureBinding | .CopySrc, label = "thumbnail");

    return true;
}

// Copies a texture of the edited game into the preview's assets (or nothing for an empty handle).
copy_texture :: (from: *Assets, into: *Assets, handle: Texture_Handle) -> Texture_Handle {
    texture := get(*from.textures, handle);
    if !texture return .{};

    copy := texture.*;
    pixels: [..] u8;

    array_copy(*pixels, texture.pixels);
    copy.pixels = pixels;

    return add(*into.textures, copy);
}

// Renders what the asset's type previews as, through the preview scene.
picture_rendered :: (ed: *Editor, entry: *Thumbnail) -> bool {
    if !ensure_preview(ed) return false;

    cache := *ed.thumbnails;
    preview := cache.game;
    source := *ed.game.assets;

    mesh: Mesh;
    material := Material.{ base_color = .{ 0.72, 0.74, 0.78, 1 }, roughness = 0.55 };
    pool := entry.type.pool(source, entry.type);

    if !entry.type.preview(pool, entry.type, entry.index, *mesh, *material) return false;

    compute_bounds(*mesh);

    material.base_color_texture = copy_texture(source, *preview.assets, material.base_color_texture);
    material.metallic_roughness_texture = copy_texture(source, *preview.assets, material.metallic_roughness_texture);
    material.normal_texture = copy_texture(source, *preview.assets, material.normal_texture);
    material.occlusion_texture = copy_texture(source, *preview.assets, material.occlusion_texture);
    material.emissive_texture = copy_texture(source, *preview.assets, material.emissive_texture);

    mesh_handle := add(*preview.assets.meshes, mesh);
    material_handle := add(*preview.assets.materials, material);
    shown := spawn_with(*preview.world, Transform.{}, Mesh_Renderer.{ mesh = mesh_handle, material = material_handle });

    update_world_matrices(*preview.world);

    // A three-quarter view that fits the bounding sphere.
    center_point := ifx is_empty(mesh.bounds) then Vec3.{} else center(mesh.bounds);
    radius := max(ifx is_empty(mesh.bounds) then 0.5 else length(half_extents(mesh.bounds)), 0.01);
    direction := normalize(Vec3.{ -0.75, -0.55, -1 });
    fov := 28.0;
    distance := radius / sin(radians(fov * 0.5)) * 1.08;

    view: Render_View;
    view.position = center_point - direction * distance;
    view.rotation = quat_look(direction);
    view.fov = fov;
    view.near = max(distance - radius * 2, 0.01);

    render_view(cache.renderer, preview, cache.target, view);
    pixels := read_pixels(cache.renderer, cache.target);

    cache.rendered += 1;

    if pixels.count == THUMBNAIL_SIZE * THUMBNAIL_SIZE * 4 {
        ensure_image(entry);
        memcpy(entry.image.pixels.data, pixels.data, pixels.count);
        finish(cache, entry);
    }

    Basic.free(pixels.data);

    // The preview keeps only its lights.
    despawn(*preview.world, shown);
    remove_asset(*preview.assets.meshes, mesh_handle);
    remove_asset(*preview.assets.materials, material_handle);

    for handle: Texture_Handle.[material.base_color_texture, material.metallic_roughness_texture, material.normal_texture, material.occlusion_texture, material.emissive_texture] {
        if handle.generation remove_asset(*preview.assets.textures, handle);
    }

    return entry.ready;
}
