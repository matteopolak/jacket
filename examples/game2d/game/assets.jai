// Where the game's files come from: a zip pack (read with Extensions/Archive, which inflates deflated entries and
// checks their CRC) or, while developing, a loose folder that
// File_Watcher watches so a saved PNG or WAV shows up in the running game.

Sound_Id :: enum u8 {
    SHOOT;
    HIT;
    EXPLODE;
    PICKUP;
    MUSIC;
}

SOUND_FILES :: string.["shoot.wav", "hit.wav", "explode.wav", "pickup.wav", "music.ogg"];

Assets :: struct {
    directory: string; // loose files, when not loading from a pack
    pack: Zip.Archive;
    pack_bytes: string; // the zip file, which the archive reads from
    packed: bool;

    sounds: [SOUND_FILES.count] *SP.Sound_Data;
    watcher: File_Watcher(Assets);
    watching: bool;
    changed: [..] string; // names the watcher saw, handled by `assets_apply_changes`
    reloads: s64;
}

assets_open_pack :: (assets: *Assets, path: string) -> bool {
    bytes, read := read_entire_file(path);

    if !read return false;

    archive, error := Zip.read_archive(cast([] u8) bytes, .ZIP);

    if error.kind != .NONE {
        Zip.free_archive(*error);
        free(bytes);

        return false;
    }

    assets.pack = archive;
    assets.pack_bytes = bytes;
    assets.packed = true;

    return true;
}

assets_open_directory :: (assets: *Assets, path: string) -> bool {
    if !file_exists(join(path, "/sprites.png")) return false;

    assets.directory = copy_string(path);

    return true;
}

assets_close :: (assets: *Assets) {
    if assets.watching deinit(*assets.watcher);

    if assets.packed {
        Zip.free_archive(*assets.pack);
        free(assets.pack_bytes);
    }
}

// The bytes of `name`, which the caller frees.
asset_bytes :: (assets: *Assets, name: string) -> [] u8, bool {
    if assets.packed return read_pack_entry(*assets.pack, name);

    contents, ok := read_entire_file(join(assets.directory, "/", name));

    return cast([] u8) contents, ok;
}

read_pack_entry :: (pack: *Zip.Archive, name: string) -> [] u8, bool {
    for entry, index: pack.entries {
        if entry.name != name continue;

        data, error := Zip.read_entry(pack, index);

        if error.kind != .NONE {
            print("pack: % is damaged (%)\n", name, error.message);
            Zip.free_archive(*error);

            return .[], false;
        }

        // A stored entry points into the pack, so the caller always gets a copy it can free.
        if data.owned return data.bytes, true;

        copy: [] u8;

        copy.count = data.bytes.count;
        copy.data = alloc(copy.count);
        memcpy(copy.data, data.bytes.data, copy.count);

        return copy, true;
    }

    return .[], false;
}

load_texture :: (assets: *Assets, texture: *Texture, name: string, nearest := false) -> bool {
    bytes, ok := asset_bytes(assets, name);

    if !ok return false;

    defer free(bytes.data);

    if !texture_load_from_memory(texture, bytes) return false;

    if nearest sample_nearest(texture);

    return true;
}

// Draws the texture's pixels as hard squares when it is scaled, which pixel-art sheets and fonts need.
sample_nearest :: (texture: *Texture) {
    immediate_flush();
    GLFilter.gl.glBindTexture(GLFilter.GL_TEXTURE_2D, texture.gl_handle);
    GLFilter.gl.glTexParameteri(GLFilter.GL_TEXTURE_2D, GLFilter.GL_TEXTURE_MIN_FILTER, cast(s32) GLFilter.GL_NEAREST);
    GLFilter.gl.glTexParameteri(GLFilter.GL_TEXTURE_2D, GLFilter.GL_TEXTURE_MAG_FILTER, cast(s32) GLFilter.GL_NEAREST);
}

GLFilter :: #import "GL";

load_sound :: (assets: *Assets, id: Sound_Id) -> bool {
    name := SOUND_FILES[cast(s64) id];
    bytes, ok := asset_bytes(assets, name);

    if !ok return false;

    // The sound's bytes stay in `buffer` for as long as the sound lives. A reload decodes into the same
    // `Sound_Data` so pointers to it stay good: the streams that play the old one end first, then its
    // bytes are freed.
    decoded := SP.load_audio_data(name, cast(string) bytes);

    if !decoded.loaded {
        free(bytes.data);

        return false;
    }

    existing := assets.sounds[cast(s64) id];

    if existing {
        SP.stop_stream_abruptly(existing);
        free(existing.buffer.data);
        existing.* = decoded;

        return true;
    }

    data := New(SP.Sound_Data);

    data.* = decoded;
    assets.sounds[cast(s64) id] = data;

    return true;
}

on_asset_change :: (watcher: *File_Watcher(Assets), change: *File_Change, assets: *Assets) {
    if change.events & .REMOVED return;

    name := path_filename(change.full_path);

    for SOUND_FILES if it == name {
        array_add(*assets.changed, copy_string(name));

        return;
    }

    if name == "sprites.png" || name == "font.png" array_add(*assets.changed, copy_string(name));
}

assets_watch :: (assets: *Assets) -> bool {
    if assets.packed || !assets.directory return false;

    assets.watcher.merge_window_seconds = 0.15;
    if !init(*assets.watcher, on_asset_change, assets) return false;

    if !add_directories(*assets.watcher, assets.directory) {
        deinit(*assets.watcher);

        return false;
    }

    assets.watching = true;

    return true;
}

// Call once a frame, on the thread that owns the OpenGL context. Returns the names it reloaded.
assets_poll :: (assets: *Assets, renderer: *Renderer) -> [] string {
    reloaded: [..] string;

    reloaded.allocator = temp;

    if !assets.watching return reloaded;

    process_changes(*assets.watcher);

    for assets.changed {
        ok := false;

        if it == "sprites.png" {
            replacement: Texture;

            ok = load_texture(assets, *replacement, it);

            if ok {
                texture_destroy(*renderer.sheet);
                renderer.sheet = replacement;
            }
        } else if it == "font.png" {
            replacement: Texture;

            ok = load_texture(assets, *replacement, it, true);

            if ok {
                texture_destroy(*renderer.font);
                renderer.font = replacement;
            }
        } else {
            ok = reload_sound_named(assets, it);
        }

        if ok {
            assets.reloads += 1;
            array_add(*reloaded, it);
        }
    }

    array_reset_keeping_memory(*assets.changed);

    return reloaded;
}

reload_sound_named :: (assets: *Assets, name: string) -> bool {
    for SOUND_FILES if it == name return load_sound(assets, cast(Sound_Id) it_index);

    return false;
}
