// Asset loading from files: images, glTF models and sounds, and hot reload.
//
// Paths are relative to `assets.root`. Every file-backed asset records its path and the file's
// modification time in `Asset_Source`; `poll_hot_reload` compares the time again and reloads a
// changed file into the same handles, so everything that names the asset sees the new data. Loading
// a file twice therefore updates the assets in place instead of adding copies: assets are matched
// by name (the path for textures and sounds, `path/...` for the parts of a model).
//
// ```jai,no_run
// game := create_game(.{ window = false, asset_root = "assets" });
// defer destroy_game(game);
// wood := load_texture(*game.assets, "wood.png");
// model := load_gltf(game, "robot/robot.gltf");
// root := instantiate_model(game, model, .{ position = Vec3.{ 0, 0, -5 } });
// enable_hot_reload(game);
// ```

// One drawable part of a model: a mesh with the material it is drawn with.
Model_Primitive :: struct {
    mesh: Mesh_Handle;
    material: Material_Handle;
}

// A glTF mesh: a run of primitives in `Model.primitives`.
Model_Mesh :: struct {
    name: string;
    first: s32;
    count: s32;
}

// A node of a model's hierarchy. Indices are into `Model.nodes` and `Model.meshes`; -1 is none.
// Node `i` is glTF node `i`.
Model_Node :: struct {
    name: string;
    transform: Transform;
    mesh: s32 = -1;
    skin: s32 = -1;
    children: [..] s32;
}

// What `load_gltf` produced: handles to the assets it added and the node tree to instantiate.
Model :: struct {
    name: string;
    path: string;
    ok: bool;
    error: string;
    meshes: [..] Model_Mesh;
    primitives: [..] Model_Primitive;
    materials: [..] Material_Handle;
    textures: [..] Texture_Handle;
    nodes: [..] Model_Node;
    roots: [..] s32; // the nodes of the default scene
}

// Releases a model's arrays (not the assets; see `unload_model`).
free_model :: (model: *Model) {
    for *model.nodes array_free(it.children);

    array_free(model.meshes);
    array_free(model.primitives);
    array_free(model.materials);
    array_free(model.textures);
    array_free(model.nodes);
    array_free(model.roots);
    model.* = .{};
}

// Removes every asset a model added from the pools; handles to them go stale.
unload_model :: (assets: *Assets, model: *Model) {
    for model.primitives remove_asset(*assets.meshes, it.mesh);
    for model.textures remove_asset(*assets.textures, it);
    for model.materials remove_asset(*assets.materials, it);
    free_model(model);
}

// Loads an image file (PNG, JPEG, QOI, BMP, PNM) as an RGBA8 texture. `srgb` says the colours are
// gamma encoded (colour maps); pass false for data such as normal maps. An empty handle means the
// file could not be read or decoded (the reason is logged).
//
// ```jai,no_run
// albedo := load_texture(*game.assets, "brick.png");
// normals := load_texture(*game.assets, "brick_n.png", srgb = false);
// ```
load_texture :: (assets: *Assets, path: string, srgb := true) -> Texture_Handle {
    full := resolve_asset_path(assets, path);
    modified, found := game_file_info(full);

    if !found {
        log("texture '%' not found", full, level = .WARNING);
        return .{};
    }

    bytes, ok := read_game_file(full);
    if !ok {
        log("cannot read texture '%'", full, level = .WARNING);
        return .{};
    }

    defer Basic.free(bytes.data);

    texture, decoded := decode_texture(bytes, srgb);
    if !decoded {
        log("cannot decode texture '%'", full, level = .WARNING);
        return .{};
    }

    return put_asset(*assets.textures, texture, path, path, modified);
}

// Decodes image file bytes into a texture. False if the bytes are not a supported image.
//
// ```jai
// pixels := Image.make_image(2, 2, .RGBA8);
// defer Image.free(*pixels);
// png, _ := Image.encode_image(pixels, .PNG);
// defer array_free(png);
// texture, ok := decode_texture(cast(string) png, true);
// defer release_asset(*texture);
// assert(ok && texture.width == 2 && texture.pixels.count == 16);
// ```
decode_texture :: (bytes: string, srgb := true) -> Texture, bool {
    image, error := Image.decode_image_as(cast([] u8) bytes, .RGBA8);
    if error.kind != .NONE return .{}, false;

    defer Image.free(*image);

    texture: Texture;
    texture.width = image.width;
    texture.height = image.height;
    texture.format = ifx srgb then Texture_Format.RGBA8_SRGB else .RGBA8;
    array_resize(*texture.pixels, image.pixels.count, initialize = false);
    memcpy(texture.pixels.data, image.pixels.data, image.pixels.count);

    return texture, true;
}

// Loads a sound file: WAV (8, 16, 24 and 32-bit PCM, 32 and 64-bit float) or Ogg Vorbis (not in the
// wasm build). An empty handle means failure (logged).
//
// ```jai,no_run
// shot := load_sound(*game.assets, "shot.wav");
// ```
load_sound :: (assets: *Assets, path: string) -> Audio_Handle {
    full := resolve_asset_path(assets, path);
    modified, found := game_file_info(full);

    if !found {
        log("sound '%' not found", full, level = .WARNING);
        return .{};
    }

    bytes, ok := read_game_file(full);
    if !ok {
        log("cannot read sound '%'", full, level = .WARNING);
        return .{};
    }

    defer Basic.free(bytes.data);

    clip, decoded := decode_sound(bytes, path);
    if !decoded {
        log("cannot decode sound '%'", full, level = .WARNING);
        return .{};
    }

    return put_asset(*assets.clips, clip, path, path, modified);
}

// Decodes sound file bytes; `name` picks the format by its extension (`.wav` or `.ogg`), or the
// bytes' own signature when the extension says nothing.
decode_sound :: (bytes: string, name: string) -> Audio_Clip, bool {
    is_ogg := ends_with_nocase(name, ".ogg") || begins_with(bytes, "OggS");

    if is_ogg {
        #if OS != .WASM return decode_ogg(bytes);
        else return .{}, false;
    }

    return decode_wav(bytes);
}

// Decodes a WAV file into float samples in -1..1.
//
// ```jai
// clip := Audio_Clip.{ channels = 1, sample_rate = 8000 };
// array_add(*clip.samples, 0.0, 0.5, -0.5);
// defer release_asset(*clip);
// bytes := encode_wav(clip);
// defer Basic.free(bytes.data);
// back, ok := decode_wav(bytes);
// defer release_asset(*back);
// assert(ok && back.sample_rate == 8000 && back.samples.count == 3);
// ```
decode_wav :: (bytes: string) -> Audio_Clip, bool {
    clip: Audio_Clip;
    if bytes.count < 12 || !begins_with(bytes, "RIFF") || !begins_with(slice(bytes, 8, 4), "WAVE") return clip, false;

    format_tag: u32;
    channels: u32;
    rate: u32;
    bits: u32;
    data: string;
    have_format := false;
    cursor := 12;

    while cursor + 8 <= bytes.count {
        id := slice(bytes, cursor, 4);
        length := cast(s64) read_u32_le(bytes, cursor + 4);

        cursor += 8;
        available := min(length, bytes.count - cursor);

        if id == "fmt " && available >= 16 {
            format_tag = read_u16_le(bytes, cursor);
            channels = read_u16_le(bytes, cursor + 2);
            rate = read_u32_le(bytes, cursor + 4);
            bits = read_u16_le(bytes, cursor + 14);

            // WAVE_FORMAT_EXTENSIBLE keeps the real format in the first two bytes of its sub-format.
            if format_tag == 0xFFFE && available >= 26 format_tag = read_u16_le(bytes, cursor + 24);

            have_format = true;
        } else if id == "data" {
            data = slice(bytes, cursor, available);
            break;
        }

        cursor += length + (length & 1);
    }

    if !have_format || channels == 0 || rate == 0 return clip, false;

    is_float := format_tag == 3;
    if !is_float && format_tag != 1 return clip, false;

    bytes_per_sample := cast(s64) bits / 8;
    if bytes_per_sample < 1 || bytes_per_sample > 8 return clip, false;
    if is_float && bytes_per_sample != 4 && bytes_per_sample != 8 return clip, false;
    if !is_float && bytes_per_sample > 4 return clip, false;

    count := data.count / bytes_per_sample;
    count -= count % cast(s64) channels;
    array_resize(*clip.samples, count, initialize = false);

    for i: 0..count - 1 {
        at := i * bytes_per_sample;
        value: float;

        if is_float {
            if bytes_per_sample == 4 {
                raw := read_u32_le(data, at);
                value = <<cast(*float) *raw;
            } else {
                raw := cast(u64) read_u32_le(data, at) | ((cast(u64) read_u32_le(data, at + 4)) << 32);
                value = cast(float) (<<cast(*float64) *raw);
            }
        } else if bytes_per_sample == 1 {
            value = (cast(float) cast(s32) data[at] - 128) / 128;
        } else if bytes_per_sample == 2 {
            raw := cast,trunc(s16) read_u16_le(data, at);
            value = cast(float) raw / 32768;
        } else if bytes_per_sample == 3 {
            packed := ((cast(u32) data[at]) << 8) | ((cast(u32) data[at + 1]) << 16) | ((cast(u32) data[at + 2]) << 24);
            value = cast(float) (cast,trunc(s32) packed >> 8) / 8388608;
        } else {
            raw := cast,trunc(s32) read_u32_le(data, at);
            value = cast(float) (cast(float64) raw / 2147483648.0);
        }

        clip.samples[i] = clamp(value, -1, 1);
    }

    clip.channels = cast(s32) channels;
    clip.sample_rate = cast(s32) rate;

    return clip, true;
}

// Encodes a clip as a WAV file: 16-bit PCM, or 32-bit float when `float_format` is set. The bytes
// are allocated with the current allocator.
encode_wav :: (clip: Audio_Clip, float_format := false) -> string {
    bytes_per_sample := ifx float_format then 4 else 2;
    data_size := clip.samples.count * bytes_per_sample;

    builder: String_Builder;

    defer free_buffers(*builder);

    append(*builder, "RIFF");
    put_u32_le(*builder, cast(u32) (36 + data_size));
    append(*builder, "WAVEfmt ");
    put_u32_le(*builder, 16);
    put_u16_le(*builder, ifx float_format then 3 else 1);
    put_u16_le(*builder, cast(u16) clip.channels);
    put_u32_le(*builder, cast(u32) clip.sample_rate);
    put_u32_le(*builder, cast(u32) (clip.sample_rate * clip.channels * bytes_per_sample));
    put_u16_le(*builder, cast(u16) (clip.channels * bytes_per_sample));
    put_u16_le(*builder, cast(u16) (bytes_per_sample * 8));
    append(*builder, "data");
    put_u32_le(*builder, cast(u32) data_size);

    for clip.samples {
        if float_format {
            value := it;
            put_u32_le(*builder, <<cast(*u32) *value);
        } else {
            scaled := clamp(it, -1, 1) * 32767;
            rounded := cast(s32) (scaled + ifx scaled < 0 then -0.5 else 0.5);
            put_u16_le(*builder, cast,trunc(u16) rounded);
        }
    }

    return builder_to_string(*builder);
}

// Reloads every file-backed asset whose file changed since it was loaded, in place, and bumps the
// asset's version. Returns how many files were reloaded. `assets.reload_checks` counts file times
// looked at, `assets.reloads` files reloaded. Does nothing in the wasm build.
//
// ```jai,no_run
// changed := poll_hot_reload(game);
// ```
poll_hot_reload :: (game: *Game) -> s64 {
    return poll_hot_reload(*game.assets);
}

// `poll_hot_reload` for a bare set of assets.
poll_hot_reload :: (assets: *Assets) -> s64 {
    #if OS == .WASM {
        return 0;
    } else {
        mark := get_temporary_storage_mark();

        defer set_temporary_storage_mark(mark);

        // Each file is looked at once per poll, however many assets came from it.
        seen: [..] Seen_File;
        seen.allocator = temp;
        changed: [..] s64;
        changed.allocator = temp;

        collect_changed(assets, *assets.meshes, *seen, *changed);
        collect_changed(assets, *assets.materials, *seen, *changed);
        collect_changed(assets, *assets.textures, *seen, *changed);
        collect_changed(assets, *assets.clips, *seen, *changed);
        collect_changed(assets, *assets.prefabs, *seen, *changed);

        reloaded: s64;

        for changed {
            file := seen[it];
            ok := reload_file(assets, file.path);

            if ok {
                assets.reloads += 1;
                reloaded += 1;
            }

            mark_current(assets, file.path, file.modified);
        }

        return reloaded;
    }
}

// Starts checking for changed files every `every_frames` frames, from a system in PRE_UPDATE.
// Calling it again only changes the interval. Does nothing in the wasm build.
enable_hot_reload :: (game: *Game, every_frames: s32 = 30) {
    #if OS != .WASM {
        existing := cast(*Hot_Reload) find_service(game, "hot_reload");
        if existing {
            existing.every_frames = max(every_frames, 1);
            return;
        }

        state := New(Hot_Reload);
        state.every_frames = max(every_frames, 1);
        add_service(game, "hot_reload", state, (g: *Game, data: *void) {
            Basic.free(data);
        });
        add_system(game, "hot reload", .PRE_UPDATE, (g: *Game) {
            state := cast(*Hot_Reload) find_service(g, "hot_reload");
            if g.time.frame % state.every_frames == 0 poll_hot_reload(g);
        }, edit_mode = true);
    }
}

// Instantiates a loaded model into entities: one per node, with `Transform`, `Name` and `Parent`,
// and a `Mesh_Renderer` on nodes that have a mesh (a mesh with several primitives gets one child
// entity per primitive). Returns the root entity, which carries `transform` and holds the scene's
// nodes. Returns NO_ENTITY if the model did not load.
//
// ```jai,no_run
// model := load_gltf(game, "robot.gltf");
// robot := instantiate_model(game, model, .{ position = Vec3.{ 0, 0, -3 } });
// ```
instantiate_model :: (game: *Game, model: Model, transform: Transform = .{}) -> Entity {
    if !model.ok return NO_ENTITY;

    world := *game.world;
    root := spawn_with(world, transform, Name.{ intern(model.name) });

    for model.roots instantiate_node(world, model, it, root);

    return root;
}

// Loads a glTF or GLB file: its meshes, materials and textures become assets, and the node tree
// stays in the returned `Model` for `instantiate_model`. Each glTF primitive is one `Mesh` with
// positions, normals, uvs and tangents (missing normals and tangents are computed) and, when the
// file has them, skin joints and weights. Check `model.ok`; on failure `model.error` says why.
//
// If the animation module defines `import_gltf_skins_and_animations(asset, model, assets)` it runs
// after the geometry is in, to bring in skins and animation clips.
//
// ```jai,no_run
// model := load_gltf(game, "BoxTextured.gltf");
// assert(model.ok);
// ```
load_gltf :: (game: *Game, path: string) -> Model {
    return load_gltf(*game.assets, path);
}

// `load_gltf` for a bare set of assets.
load_gltf :: (assets: *Assets, path: string) -> Model {
    full := resolve_asset_path(assets, path);
    modified, found := game_file_info(full);

    if !found return failed_model(path, tprint("file '%' not found", full));

    bytes, ok := read_game_file(full);
    if !ok return failed_model(path, tprint("cannot read '%'", full));

    defer Basic.free(bytes.data);

    folder := path_directory(full);
    model := import_gltf(assets, bytes, path, folder, modified);

    if !model.ok log("glTF '%': %", full, model.error, level = .WARNING);

    return model;
}

// Builds a model from glTF or GLB bytes held in memory. `name` prefixes the asset names; external
// files are looked up under `folder` (empty: only embedded data).
import_gltf :: (assets: *Assets, bytes: string, name: string, folder: string, modified: Apollo_Time = .{}) -> Model {
    resolver: Gltf_Resolver;
    folder_copy := folder;

    if folder.count {
        #if OS == .WASM {
            resolver = .{ gltf_fetch_resolve, *folder_copy };
        } else {
            resolver = .{ gltf_local_resolve, *folder_copy };
        }
    }

    asset, error := gltf_load(bytes, resolver);

    defer gltf_error_free(*error);
    if error.kind != .NONE return failed_model(name, tprint("% (%)", error.message, error.path));

    defer gltf_free(*asset);

    importer: Gltf_Importer;
    importer.assets = assets;
    importer.asset = *asset;
    importer.name = name;
    importer.folder = folder_copy;
    importer.modified = modified;
    importer.model.name = intern(ifx asset.document.name.count then asset.document.name else base_name(name));
    importer.model.path = intern(name);
    importer.model.ok = true;
    importer.model_textures.allocator = temp;

    mark := get_temporary_storage_mark();

    defer set_temporary_storage_mark(mark);

    importer.cache.allocator = temp;
    for 0..asset.document.images.count * 2 - 1 array_add(*importer.cache, Texture_Handle.{});

    import_materials(*importer);
    import_meshes(*importer);
    import_nodes(*importer);

    #if #exists(import_gltf_skins_and_animations) {
        import_gltf_skins_and_animations(*asset, *importer.model, assets);
    }

    return importer.model;
}

#scope_module

// Where the hot-reload system keeps its interval.
Hot_Reload :: struct {
    every_frames: s32 = 30;
}

// The full path of an asset: relative paths start at `assets.root`.
resolve_asset_path :: (assets: *Assets, path: string) -> string {
    if path.count == 0 || path[0] == #char "/" || (path.count > 1 && path[1] == #char ":") return path;
    if assets.root.count == 0 || assets.root == "." return path;
    return tprint("%/%", assets.root, path);
}

// Adds an asset read from a file, or replaces the asset of that name that came from the same file,
// so a reload keeps every handle valid.
put_asset :: (pool: *Pool($T), item: T, name: string, path: string, modified: Apollo_Time) -> Handle(T) {
    existing := find(pool, name);
    handle: Handle(T);

    if is_valid(existing) && pool.sources[existing.index].path == path {
        old := get(pool, existing);

        release_asset(old);
        old.* = item;
        touch(pool, existing);
        handle = existing;
    } else {
        handle = add(pool, item, name);
    }

    pool.sources[handle.index] = .{ intern(path), modified };

    return handle;
}

#scope_file

Basic :: #import "Basic";
File :: #import "File";
File_Utilities :: #import "File_Utilities";
Image :: #import "Extensions/Image";
#import "String";
#import "Extensions/Gltf";
#import "Hash_Table";
#import "Base64";

#if OS != .WASM {
    #import "stb_vorbis";
}

// A file looked at during a poll.
Seen_File :: struct {
    path: string;
    modified: Apollo_Time;
    exists: bool;
}

// State while turning one glTF document into assets.
Gltf_Importer :: struct {
    assets: *Assets;
    asset: *Gltf_Asset;
    name: string;
    folder: string;
    modified: Apollo_Time;
    model: Model;
    cache: [..] Texture_Handle; // by image, two entries (linear, sRGB) each
    model_textures: [..] Texture_Handle;
    default_material: Material_Handle;
}

failed_model :: (path: string, message: string) -> Model {
    model: Model;
    model.path = intern(path);
    model.name = intern(base_name(path));
    model.error = intern(message);

    return model;
}

// The part of a path after the last slash.
base_name :: (path: string) -> string {
    slash := find_index_from_right(path, #char "/");
    if slash < 0 return path;
    return slice(path, slash + 1, path.count - slash - 1);
}

// The part of a path before the last slash ("" if none).
path_directory :: (path: string) -> string {
    slash := find_index_from_right(path, #char "/");
    if slash < 0 return "";
    return slice(path, 0, slash);
}

ends_with_nocase :: (text: string, suffix: string) -> bool {
    if text.count < suffix.count return false;

    for 0..suffix.count - 1 {
        a := text[text.count - suffix.count + it];
        b := suffix[it];
        if a >= #char "A" && a <= #char "Z" a += 32;
        if a != b return false;
    }

    return true;
}

read_u16_le :: (bytes: string, at: s64) -> u32 {
    if at < 0 || at + 2 > bytes.count return 0;
    return (cast(u32) bytes[at]) | ((cast(u32) bytes[at + 1]) << 8);
}

read_u32_le :: (bytes: string, at: s64) -> u32 {
    if at < 0 || at + 4 > bytes.count return 0;
    return (cast(u32) bytes[at]) | ((cast(u32) bytes[at + 1]) << 8) | ((cast(u32) bytes[at + 2]) << 16) | ((cast(u32) bytes[at + 3]) << 24);
}

put_u16_le :: (builder: *String_Builder, value: u16) {
    append(builder, string.{ 1, *cast(u8) (value & 0xFF) });
    append(builder, string.{ 1, *cast(u8) (value >> 8) });
}

put_u32_le :: (builder: *String_Builder, value: u32) {
    for 0..3 {
        byte := cast(u8) ((value >> cast(u32) (it * 8)) & 0xFF);
        append(builder, string.{ 1, *byte });
    }
}

// Decodes Ogg Vorbis bytes with stb_vorbis.
#if OS != .WASM decode_ogg :: (bytes: string) -> Audio_Clip, bool {
    clip: Audio_Clip;
    error: s32;
    stream := stb_vorbis_open_memory(bytes.data, cast(s32) bytes.count, *error, null);

    if !stream return clip, false;

    defer stb_vorbis_close(stream);

    info := stb_vorbis_get_info(stream);
    if info.channels <= 0 return clip, false;

    channels := info.channels;
    frames := cast(s64) stb_vorbis_stream_length_in_samples(stream);

    array_resize(*clip.samples, frames * channels, initialize = false);

    filled: s64;
    while filled < frames {
        remaining := (frames - filled) * channels;
        got := stb_vorbis_get_samples_float_interleaved(stream, channels, clip.samples.data + filled * channels, cast(s32) remaining);
        if got <= 0 break;
        filled += got;
    }

    clip.samples.count = filled * channels;
    clip.channels = channels;
    clip.sample_rate = cast(s32) info.sample_rate;

    return clip, true;
}

// The index of a path in the list of files seen this poll, or -1.
find_seen :: (seen: [] Seen_File, path: string) -> s64 {
    for seen if it.path == path return it_index;
    return -1;
}

// Looks at the files of one pool's assets, adding the files that changed to `changed` (indices into
// `seen`).
collect_changed :: (assets: *Assets, pool: *Pool($T), seen: *[..] Seen_File, changed: *[..] s64) {
    for pool.sources {
        if !it.path.count || is_free(pool, cast(u32) it_index) continue;

        index := find_seen(seen.*, it.path);

        if index < 0 {
            modified, _, found := File_Utilities.file_modtime_and_size(resolve_asset_path(assets, it.path));
            assets.reload_checks += 1;
            array_add(seen, .{ it.path, modified, found });
            index = seen.count - 1;
        }

        file := seen.*[index];
        if !file.exists || compare_apollo_times(file.modified, it.modified) == 0 continue;

        already := false;
        for changed.* if it == index already = true;
        if !already array_add(changed, index);
    }
}

// Whether a path is a glTF container, which reloads as a whole model.
is_model_path :: (path: string) -> bool {
    return ends_with_nocase(path, ".gltf") || ends_with_nocase(path, ".glb");
}

// Reloads one changed file into the assets that came from it.
reload_file :: (assets: *Assets, path: string) -> bool {
    if is_prefab_path(path) return reload_prefab(assets, path);

    if is_model_path(path) {
        model := load_gltf(assets, path);
        defer free_model(*model);
        return model.ok;
    }

    full := resolve_asset_path(assets, path);
    _, _, found := File_Utilities.file_modtime_and_size(full);

    if !found return false;

    bytes, ok := read_game_file(full);
    if !ok return false;

    defer Basic.free(bytes.data);

    reloaded := false;

    for handle: handles(*assets.textures) {
        if assets.textures.sources[handle.index].path != path continue;

        item := get(*assets.textures, handle);
        texture, decoded := decode_texture(bytes, item.format == .RGBA8_SRGB);

        if !decoded continue;

        texture.mipmaps = item.mipmaps;
        texture.repeat = item.repeat;
        texture.nearest = item.nearest;
        release_asset(item);
        item.* = texture;
        touch(*assets.textures, handle);
        reloaded = true;
    }

    for handle: handles(*assets.clips) {
        if assets.clips.sources[handle.index].path != path continue;

        clip, decoded := decode_sound(bytes, path);
        if !decoded continue;

        item := get(*assets.clips, handle);

        release_asset(item);
        item.* = clip;
        touch(*assets.clips, handle);
        reloaded = true;
    }

    return reloaded;
}

// Records `modified` as the file time of every asset that came from `path`.
mark_current :: (assets: *Assets, path: string, modified: Apollo_Time) {
    mark_pool(*assets.meshes, path, modified);
    mark_pool(*assets.materials, path, modified);
    mark_pool(*assets.textures, path, modified);
    mark_pool(*assets.clips, path, modified);
    mark_pool(*assets.prefabs, path, modified);
}

mark_pool :: (pool: *Pool($T), path: string, modified: Apollo_Time) {
    for *pool.sources if it.path == path it.modified = modified;
}

instantiate_node :: (world: *World, model: Model, index: s32, parent: Entity) {
    node := model.nodes[index];
    e := spawn_with(world, node.transform, Name.{ node.name }, Parent.{ parent });

    if node.mesh >= 0 {
        mesh := model.meshes[node.mesh];

        if mesh.count == 1 {
            part := model.primitives[mesh.first];
            add(world, e, Mesh_Renderer.{ mesh = part.mesh, material = part.material });
        } else for j: 0..mesh.count - 1 {
            part := model.primitives[mesh.first + j];
            spawn_with(world, Transform.{}, Name.{ intern(tprint("%.%", mesh.name, j)) }, Parent.{ e },
                       Mesh_Renderer.{ mesh = part.mesh, material = part.material });
        }
    }

    for node.children instantiate_node(world, model, it, e);
}

// The name an asset of the model gets: unique per file, stable across reloads.
part_name :: (importer: *Gltf_Importer, kind: string, a: s64, b: s64 = -1) -> string {
    if b < 0 return tprint("%/%/%", importer.name, kind, a);
    return tprint("%/%/%/%", importer.name, kind, a, b);
}

// The bytes of image `index`: embedded in a buffer view, a data URI, or a file next to the model. `owned`
// bytes are the caller's to free.
image_bytes :: (importer: *Gltf_Importer, index: s64) -> bytes: string, ok: bool, owned: bool {
    document := *importer.asset.document;
    image := document.images[index];

    if image.buffer_view.state == .SET {
        view := document.buffer_views[image.buffer_view.value];
        buffer := importer.asset.buffers[view.buffer];
        if view.byte_offset + view.byte_length > buffer.count return "", false, false;
        return slice(buffer, view.byte_offset, view.byte_length), true, false;
    }

    if begins_with(image.uri, "data:") {
        comma := find_index_from_left(image.uri, #char ",");
        if comma < 0 return "", false, false;
        decoded, ok := base64_decode(slice(image.uri, comma + 1, image.uri.count - comma - 1),, temp);
        return decoded, ok, false;
    }

    if image.uri.count && importer.folder.count {
        folder := importer.folder;

        bytes: string;
        ok: bool;

        #if OS == .WASM {
            bytes, ok = gltf_fetch_resolve(*folder, image.uri, 256 * 1024 * 1024);
        } else {
            bytes, ok = gltf_local_resolve(*folder, image.uri, 256 * 1024 * 1024);
        }

        return bytes, ok, true;
    }

    return "", false, false;
}

// The texture asset for glTF texture `index`, decoded on first use (colour data is sRGB).
texture_for :: (importer: *Gltf_Importer, index: s64, srgb: bool) -> Texture_Handle {
    document := *importer.asset.document;
    if index >= document.textures.count return .{};

    source := document.textures[index].source;
    if source.state != .SET || source.value >= document.images.count return .{};

    slot := source.value * 2 + ifx srgb then 1 else 0;
    if is_valid(importer.cache[slot]) return importer.cache[slot];

    bytes, ok, owned := image_bytes(importer, source.value);
    if !ok return .{};

    defer if owned Basic.free(bytes.data);

    texture, decoded := decode_texture(bytes, srgb);
    if !decoded {
        log("glTF '%': image % cannot be decoded", importer.name, source.value, level = .WARNING);
        return .{};
    }

    if document.textures[index].sampler.state == .SET {
        sampler := document.samplers[document.textures[index].sampler.value];
        texture.repeat = sampler.wrap_s != .CLAMP_TO_EDGE;
        texture.nearest = sampler.mag_filter.state == .SET && sampler.mag_filter.value == .NEAREST;
    }

    handle := put_asset(*importer.assets.textures, texture, part_name(importer, ifx srgb then "texture-srgb" else "texture", source.value),
                        importer.name, importer.modified);

    importer.cache[slot] = handle;
    array_add(*importer.model.textures, handle);

    return handle;
}

import_materials :: (importer: *Gltf_Importer) {
    document := *importer.asset.document;

    for source: document.materials {
        material: Material;

        if source.pbr_metallic_roughness {
            pbr := source.pbr_metallic_roughness;

            material.base_color = .{ pbr.base_color_factor[0], pbr.base_color_factor[1], pbr.base_color_factor[2], pbr.base_color_factor[3] };
            material.metallic = pbr.metallic_factor;
            material.roughness = pbr.roughness_factor;

            if pbr.base_color_texture {
                material.base_color_texture = texture_for(importer, pbr.base_color_texture.index, true);
                material.uv_scale = texture_scale(pbr.base_color_texture);
            }

            if pbr.metallic_roughness_texture {
                material.metallic_roughness_texture = texture_for(importer, pbr.metallic_roughness_texture.index, false);
            }
        } else {
            // The spec's defaults when the object is absent.
            material.metallic = 1;
            material.roughness = 1;
        }

        if source.normal_texture {
            material.normal_texture = texture_for(importer, source.normal_texture.index, false);
            material.normal_scale = source.normal_texture.scale;
        }

        if source.occlusion_texture {
            material.occlusion_texture = texture_for(importer, source.occlusion_texture.index, false);
            material.occlusion_strength = source.occlusion_texture.strength;
        }

        if source.emissive_texture {
            material.emissive_texture = texture_for(importer, source.emissive_texture.index, true);
        }

        material.emissive = .{ source.emissive_factor[0], source.emissive_factor[1], source.emissive_factor[2], 1 };
        material.alpha_cutoff = source.alpha_cutoff;
        material.double_sided = source.double_sided;
        if source.alpha_mode == .MASK material.alpha_mode = .MASK;
        else if source.alpha_mode == .BLEND material.alpha_mode = .BLEND;

        strength, has_strength, _ := gltf_extension(*source.extensions, "KHR_materials_emissive_strength", Gltf_Emissive_Strength);
        if has_strength material.emissive_strength = strength.emissive_strength;

        _, has_unlit, _ := gltf_extension(*source.extensions, "KHR_materials_unlit", Gltf_Unlit);

        material.unlit = has_unlit;

        handle := put_asset(*importer.assets.materials, material, part_name(importer, "material", it_index), importer.name,
                            importer.modified);

        array_add(*importer.model.materials, handle);
    }
}

// The uv scale of a texture's KHR_texture_transform (1, 1 when it has none).
texture_scale :: (info: *Gltf_Texture_Info) -> Vec2 {
    transform, found, _ := gltf_extension(*info.extensions, "KHR_texture_transform", Gltf_Texture_Transform);
    if !found return .{ 1, 1 };
    return .{ transform.scale[0], transform.scale[1] };
}

// The material for a primitive without one: the spec's default (white, rough, metallic).
default_material :: (importer: *Gltf_Importer) -> Material_Handle {
    if is_valid(importer.default_material) return importer.default_material;

    material := Material.{ base_color = .{ 1, 1, 1, 1 }, metallic = 1, roughness = 1 };

    importer.default_material = put_asset(*importer.assets.materials, material, tprint("%/material/default", importer.name),
                                          importer.name, importer.modified);
    array_add(*importer.model.materials, importer.default_material);

    return importer.default_material;
}

// Reads a whole float attribute (temporary storage). `width` is the components per element.
read_attribute :: (importer: *Gltf_Importer, primitive: Gltf_Primitive, name: string, width: s64) -> [] float32, bool {
    found, index := table_find(*primitive.attributes, name);
    if !found return .[], false;

    floats, error := gltf_unpack_floats(importer.asset, index,, temp);
    if error.kind != .NONE || floats.count % width != 0 return .[], false;

    return floats, true;
}

// Builds a mesh from a triangle primitive. False for other primitive kinds or unreadable data.
build_primitive :: (importer: *Gltf_Importer, primitive: Gltf_Primitive) -> Mesh, bool {
    mesh: Mesh;

    positions, ok := read_attribute(importer, primitive, "POSITION", 3);

    if !ok return mesh, false;

    count := positions.count / 3;

    array_resize(*mesh.vertices, count, initialize = true);

    for i: 0..count - 1 mesh.vertices[i].position = .{ positions[i * 3], positions[i * 3 + 1], positions[i * 3 + 2] };

    // Indices, as triangles whatever the primitive mode.
    list: [..] u32;
    list.allocator = temp;

    if primitive.indices.state == .SET {
        cursor, error := gltf_accessor(importer.asset, primitive.indices.value);
        if error.kind != .NONE return mesh, false;

        while true {
            value, more, failure := gltf_next_index(*cursor);
            if !more || failure.kind != .NONE break;
            array_add(*list, value);
        }
    } else {
        for 0..count - 1 array_add(*list, cast(u32) it);
    }

    if primitive.mode == {
        case .TRIANGLES;
            for 0..list.count / 3 * 3 - 1 array_add(*mesh.indices, list[it]);
        case .TRIANGLE_STRIP;
            for i: 0..list.count - 3 {
                flip := i % 2 == 1;
                array_add(*mesh.indices, list[i], ifx flip then list[i + 2] else list[i + 1], ifx flip then list[i + 1] else list[i + 2]);
            }
        case .TRIANGLE_FAN;
            for i: 1..list.count - 2 array_add(*mesh.indices, list[0], list[i], list[i + 1]);
        case;
            array_free(mesh.vertices);
            return mesh, false;
    }

    for index: mesh.indices if index >= cast(u32) count {
        array_free(mesh.vertices);
        array_free(mesh.indices);
        return mesh, false;
    }

    normals, has_normals := read_attribute(importer, primitive, "NORMAL", 3);
    if has_normals && normals.count / 3 == count {
        for i: 0..count - 1 mesh.vertices[i].normal = .{ normals[i * 3], normals[i * 3 + 1], normals[i * 3 + 2] };
    } else {
        compute_normals(*mesh);
    }

    uvs, has_uvs := read_attribute(importer, primitive, "TEXCOORD_0", 2);
    if has_uvs && uvs.count / 2 == count {
        for i: 0..count - 1 mesh.vertices[i].uv = .{ uvs[i * 2], uvs[i * 2 + 1] };
    }

    tangents, has_tangents := read_attribute(importer, primitive, "TANGENT", 4);
    if has_tangents && tangents.count / 4 == count {
        for i: 0..count - 1 mesh.vertices[i].tangent = .{ tangents[i * 4], tangents[i * 4 + 1], tangents[i * 4 + 2], tangents[i * 4 + 3] };
    } else {
        compute_tangents(*mesh);
    }

    joints, has_joints := read_attribute(importer, primitive, "JOINTS_0", 4);
    weights, has_weights := read_attribute(importer, primitive, "WEIGHTS_0", 4);

    if has_joints && has_weights && joints.count / 4 == count && weights.count / 4 == count {
        array_resize(*mesh.skin, count, initialize = true);

        for i: 0..count - 1 {
            for k: 0..3 mesh.skin[i].joints[k] = cast(u16) joints[i * 4 + k];
            mesh.skin[i].weights = .{ weights[i * 4], weights[i * 4 + 1], weights[i * 4 + 2], weights[i * 4 + 3] };
        }
    }

    compute_bounds(*mesh);

    return mesh, true;
}

// Smooth vertex normals from the triangles (area weighted).
compute_normals :: (mesh: *Mesh) {
    for *mesh.vertices it.normal = .{};

    i := 0;
    while i + 2 < mesh.indices.count {
        a := mesh.indices[i];
        b := mesh.indices[i + 1];
        c := mesh.indices[i + 2];
        n := cross(mesh.vertices[b].position - mesh.vertices[a].position, mesh.vertices[c].position - mesh.vertices[a].position);

        mesh.vertices[a].normal += n;
        mesh.vertices[b].normal += n;
        mesh.vertices[c].normal += n;
        i += 3;
    }

    for *mesh.vertices {
        if length_squared(it.normal) > 0.0000001 it.normal = normalize_or_zero(it.normal);
        else it.normal = .{ 0, 1, 0 };
    }
}

import_meshes :: (importer: *Gltf_Importer) {
    document := *importer.asset.document;

    for source: document.meshes {
        entry := Model_Mesh.{ name = intern(ifx source.name.count then source.name else tprint("mesh%", it_index)),
                              first = cast(s32) importer.model.primitives.count };

        for primitive: source.primitives {
            mesh, ok := build_primitive(importer, primitive);

            if !ok {
                log("glTF '%': mesh % primitive % skipped (not readable triangles)", importer.name, it_index, it_index, level = .WARNING);
                continue;
            }

            handle := put_asset(*importer.assets.meshes, mesh, part_name(importer, "mesh", it_index, importer.model.primitives.count),
                                importer.name, importer.modified);
            material: Material_Handle;

            if primitive.material.state == .SET && primitive.material.value < importer.model.materials.count {
                material = importer.model.materials[primitive.material.value];
            } else {
                material = default_material(importer);
            }

            array_add(*importer.model.primitives, .{ handle, material });
            entry.count += 1;
        }

        array_add(*importer.model.meshes, entry);
    }
}

import_nodes :: (importer: *Gltf_Importer) {
    document := *importer.asset.document;
    model := *importer.model;
    has_parent := NewArray(document.nodes.count, bool,, temp);

    for source: document.nodes {
        node: Model_Node;
        node.name = intern(ifx source.name.count then source.name else tprint("node%", it_index));

        // A matrix that does not split into parts (shear, zero scale) keeps the identity.
        translation, rotation, scale, split := gltf_node_trs(source);

        if split {
            node.transform.position = .{ translation.x, translation.y, translation.z };
            node.transform.rotation = .{ rotation.x, rotation.y, rotation.z, rotation.w };
            node.transform.scale = .{ scale.x, scale.y, scale.z };
        }

        if source.mesh.state == .SET node.mesh = cast(s32) source.mesh.value;
        if source.skin.state == .SET node.skin = cast(s32) source.skin.value;

        for child: source.children {
            array_add(*node.children, cast(s32) child);
            has_parent[child] = true;
        }

        array_add(*model.nodes, node);
    }

    // The default scene's roots; without scenes, every node that is nobody's child.
    scene := -1;
    if document.scene.state == .SET scene = document.scene.value;
    else if document.scenes.count scene = 0;

    if scene >= 0 && scene < document.scenes.count {
        for document.scenes[scene].nodes array_add(*model.roots, cast(s32) it);
    } else {
        for has_parent if !it array_add(*model.roots, cast(s32) it_index);
    }
}
