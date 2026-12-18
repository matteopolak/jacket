// Small pictures of assets for the asset browser and the inspector. A mesh is shown lit from a
// three-quarter view, a material on a sphere, a texture as itself. Meshes and materials are drawn
// by a preview game of their own (one light, one entity, copies of the assets it needs) through a
// renderer on the UI's GPU, one picture a frame; without a GPU they stay unready and the browser
// shows an icon instead. A picture is redone when its asset's version changes.

THUMBNAIL_SIZE :: 96;

// One asset's picture.
Thumbnail :: struct {
    kind: Asset_Kind;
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

// The version of the asset an entry shows, and whether it still exists.
source_version :: (game: *Game, kind: Asset_Kind, index: u32, generation: u32) -> u32, bool {
    check :: (pool: *Pool($T)) -> u32, bool #expand {
        handle := Handle(T).{ index, generation };
        if !get(pool, handle) return 0, false;
        return version(pool, handle), true;
    }

    if #complete kind == {
        case .MESH; return check(*game.assets.meshes);
        case .MATERIAL; return check(*game.assets.materials);
        case .TEXTURE; return check(*game.assets.textures);
        case .AUDIO; #through;
        case .PREFAB; return 0, false; // no pictures for these
    }
}

// The picture of an asset: ready, or queued to be drawn. Null for kinds without pictures and for
// assets that are gone. The pointer is good until the next call.
thumbnail_for :: (ed: *Editor, kind: Asset_Kind, index: u32, generation: u32) -> *Thumbnail {
    current, alive := source_version(ed.game, kind, index, generation);
    if !alive return null;

    cache := *ed.thumbnails;
    entry: *Thumbnail;

    for *cache.list if it.kind == kind && it.index == index && it.generation == generation {
        entry = it;
        break;
    }

    if !entry {
        entry = array_add(*cache.list);
        entry.* = .{ kind = kind, index = index, generation = generation };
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

        if entry.kind == .TEXTURE {
            if picture_texture(ed, entry) return true;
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

// A texture's picture: its pixels, scaled to fit and centred on a checkerboard so transparency shows.
picture_texture :: (ed: *Editor, entry: *Thumbnail) -> bool {
    texture := get(*ed.game.assets.textures, Texture_Handle.{ entry.index, entry.generation });
    if !texture || texture.width <= 0 || texture.height <= 0 return false;

    channels := 0;

    if texture.format == {
        case .RGBA8_SRGB; #through;
        case .RGBA8; channels = 4;
        case .R8; channels = 1;
        case .RGBA16F; // float pixels: no picture
    }

    if !channels || texture.pixels.count < texture.width * texture.height * channels return false;

    cache := *ed.thumbnails;

    ensure_image(entry);

    fit := min(cast(float) THUMBNAIL_SIZE / texture.width, cast(float) THUMBNAIL_SIZE / texture.height);
    w := max(cast(int) (texture.width * fit), 1);
    h := max(cast(int) (texture.height * fit), 1);
    x0 := (THUMBNAIL_SIZE - w) / 2;
    y0 := (THUMBNAIL_SIZE - h) / 2;
    out := entry.image.pixels;

    for y: 0..THUMBNAIL_SIZE - 1 for x : 0..THUMBNAIL_SIZE - 1 {
        o := (y * THUMBNAIL_SIZE + x) * 4;
        checker: u8 = ifx ((x / 8) + (y / 8)) % 2 == 0 then 70 else 92;
        r, g, b, a := checker, checker, checker, cast(u8) 255;

        if x >= x0 && x < x0 + w && y >= y0 && y < y0 + h {
            sx := min((x - x0) * texture.width / w, texture.width - 1);
            sy := min((y - y0) * texture.height / h, texture.height - 1);
            i := (sy * texture.width + sx) * channels;

            pr, pg, pb, pa: u8;

            if channels == 4 {
                pr = texture.pixels[i];
                pg = texture.pixels[i + 1];
                pb = texture.pixels[i + 2];
                pa = texture.pixels[i + 3];
            } else {
                pr = texture.pixels[i];
                pg = pr;
                pb = pr;
                pa = 255;
            }

            blend :: (over: u8, under: u8, alpha: u8) -> u8 {
                return cast(u8) ((cast(int) over * alpha + cast(int) under * (255 - alpha)) / 255);
            }

            r = blend(pr, r, pa);
            g = blend(pg, g, pa);
            b = blend(pb, b, pa);
        }

        out[o] = r;
        out[o + 1] = g;
        out[o + 2] = b;
        out[o + 3] = a;
    }

    finish(cache, entry);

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
    copy.pixels = owned_copy(texture.pixels);

    return add(*into.textures, copy);
}

// A resizable array that owns a copy of `items` (so freeing it frees the copy).
owned_copy :: (items: [] $T) -> [..] T {
    result: [..] T;
    array_copy(*result, items);
    return result;
}

// Draws a mesh or material through the preview scene.
picture_rendered :: (ed: *Editor, entry: *Thumbnail) -> bool {
    if !ensure_preview(ed) return false;

    cache := *ed.thumbnails;
    preview := cache.game;
    source := *ed.game.assets;

    mesh: Mesh;
    material := Material.{ base_color = .{ 0.72, 0.74, 0.78, 1 }, roughness = 0.55 };

    if entry.kind == .MESH {
        original := get(*source.meshes, Mesh_Handle.{ entry.index, entry.generation });
        if !original return false;

        mesh.vertices = owned_copy(original.vertices);
        mesh.skin = owned_copy(original.skin);
        mesh.indices = owned_copy(original.indices);
        mesh.submeshes = owned_copy(original.submeshes);
        mesh.bounds = original.bounds;
        mesh.radius = original.radius;
    } else {
        original := get(*source.materials, Material_Handle.{ entry.index, entry.generation });
        if !original return false;

        material = original.*;
        material.base_color_texture = copy_texture(source, *preview.assets, original.base_color_texture);
        material.metallic_roughness_texture = copy_texture(source, *preview.assets, original.metallic_roughness_texture);
        material.normal_texture = copy_texture(source, *preview.assets, original.normal_texture);
        material.occlusion_texture = copy_texture(source, *preview.assets, original.occlusion_texture);
        material.emissive_texture = copy_texture(source, *preview.assets, original.emissive_texture);
        mesh = make_sphere(0.5, 48, 24);
    }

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
