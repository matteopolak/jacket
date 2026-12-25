// The animation timeline's model: a clip of keyframe curves, each driving one property of the
// selected entity's components ("Light.intensity", "Transform.position.y"), a playhead that scrubs
// and plays them, and the helpers the pane draws and edits with. The curves and the property paths
// are the engine's own (`Property_Clip`), so a finished timeline can be handed to the animation system.

// The timeline's state. One per editor.
Timeline :: struct {
    clip: Property_Clip; // the tracks being edited
    entity: Entity; // what they drive
    time: float; // the playhead, seconds
    playing: bool;
    speed: float = 1; @range(0,4)
    looping := true;
    view_duration: float = 5; // seconds the pane shows across its width
    selected_track: s32 = -1;
    selected_key: s32 = -1;
    rest: [..] float; // each track's property before the first scrub, put back by `timeline_restore`
    captured: bool;
    path: string; // the asset the tracks were loaded from or saved to ("" for a new clip)
    dirty: bool; // the tracks have changes that are not saved
}

// Releases the timeline's memory.
free_timeline :: (timeline: *Timeline) {
    release_asset(*timeline.clip);
    array_free(timeline.rest);
    free(timeline.path);
    timeline.* = .{};
}

// Reads the value a binding names, as the number `write_property` would write. Returns false if
// the entity lacks the component.
read_property :: (world: *World, entity: Entity, binding: Property_Binding) -> float, bool {
    base := component_pointer(world, entity, binding.component);
    if !base return 0, false;

    p := base + binding.offset;

    if binding.leaf == {
        case .FLOAT32; return (cast(*float32) p).*, true;
        case .FLOAT64; return cast(float) (cast(*float64) p).*, true;
        case .INT8; return cast(float) (cast(*s8) p).*, true;
        case .INT16; return cast(float) (cast(*s16) p).*, true;
        case .INT32; return cast(float) (cast(*s32) p).*, true;
        case .INT64; return cast(float) (cast(*s64) p).*, true;
        case .UINT8; return cast(float) (cast(*u8) p).*, true;
        case .UINT16; return cast(float) (cast(*u16) p).*, true;
        case .UINT32; return cast(float) (cast(*u32) p).*, true;
        case .UINT64; return cast(float) (cast(*u64) p).*, true;
        case .BOOL; return ifx (cast(*bool) p).* then 1.0 else 0.0, true;
        case .EULER_PITCH; #through;
        case .EULER_YAW; #through;
        case .EULER_ROLL;
            pitch, yaw, roll := quat_to_euler((cast(*Quat) p).*);
            if binding.leaf == .EULER_PITCH return degrees(pitch), true;
            if binding.leaf == .EULER_YAW return degrees(yaw), true;

            return degrees(roll), true;
    }

    return 0, false;
}

// Adds a track for a property path ("Light.intensity"). Returns its index, or -1 when the path names
// nothing animatable or the track exists already.
timeline_add_track :: (ed: *Editor, path: string) -> s64 {
    timeline := *ed.timeline;

    if !resolve_property(path).valid return -1;

    for timeline.clip.tracks if it.target == path return -1;

    add_track(*timeline.clip, path);
    timeline.dirty = true;

    // A preview holds the other tracks' earlier values; the new track has not moved its property yet.
    if timeline.captured {
        value, _ := read_property(*ed.game.world, timeline.entity, resolve_property(path));
        array_add(*timeline.rest, value);
    }

    bump_structure(ed);

    return timeline.clip.tracks.count - 1;
}

// Removes a track.
timeline_remove_track :: (ed: *Editor, index: s64) {
    timeline := *ed.timeline;
    if index < 0 || index >= timeline.clip.tracks.count return;

    timeline_restore(ed);
    release_curve(*timeline.clip.tracks[index].curve);
    array_ordered_remove_by_index(*timeline.clip.tracks, index);

    timeline.selected_track = -1;
    timeline.selected_key = -1;
    timeline.dirty = true;
    update_clip_duration(*timeline.clip);
    bump_structure(ed);
}

// Puts a key on a track at `time`. Returns the key's index.
timeline_add_key :: (ed: *Editor, track: s64, time: float, value: float) -> s64 {
    timeline := *ed.timeline;
    if track < 0 || track >= timeline.clip.tracks.count return -1;

    index := add_key(*timeline.clip.tracks[track].curve, max(time, 0), value);

    timeline.dirty = true;

    update_clip_duration(*timeline.clip);
    bump_structure(ed);

    return index;
}

// Puts a key on a track at the playhead with the property's current value.
timeline_key_here :: (ed: *Editor, track: s64) -> s64 {
    timeline := *ed.timeline;
    if track < 0 || track >= timeline.clip.tracks.count return -1;

    binding := resolve_property(timeline.clip.tracks[track].target);
    value, ok := read_property(*ed.game.world, timeline.entity, binding);

    if !ok return -1;

    return timeline_add_key(ed, track, timeline.time, value);
}

// Removes a key.
timeline_remove_key :: (ed: *Editor, track: s64, key: s64) {
    timeline := *ed.timeline;
    if track < 0 || track >= timeline.clip.tracks.count return;

    remove_key(*timeline.clip.tracks[track].curve, key);
    timeline.dirty = true;
    update_clip_duration(*timeline.clip);
    bump_structure(ed);
}

// The value of a track at a time.
timeline_value :: (ed: *Editor, track: s64, time: float) -> float {
    return evaluate(*ed.timeline.clip.tracks[track].curve, time);
}

// Remembers what every track's property is now, so scrubbing can be undone by `timeline_restore`.
timeline_capture :: (ed: *Editor) {
    timeline := *ed.timeline;
    if timeline.captured return;

    timeline.rest.count = 0;

    for track: timeline.clip.tracks {
        binding := resolve_property(track.target);
        value, _ := read_property(*ed.game.world, timeline.entity, binding);
        array_add(*timeline.rest, value);
    }

    timeline.captured = true;
}

// Forgets the captured values (the tracks changed).
timeline_release_capture :: (timeline: *Timeline) {
    timeline.captured = false;
    timeline.rest.count = 0;
}

// Puts every animated property back as it was before the timeline first moved it.
timeline_restore :: (ed: *Editor) {
    timeline := *ed.timeline;
    if !timeline.captured return;

    if alive(*ed.game.world, timeline.entity) write_rest(ed);

    timeline_release_capture(timeline);
    update_world_matrices(*ed.game.world);
    bump_values(ed);
}

// An animated component as the preview showed it.
Previewed_Component :: struct {
    component: s32;
    bytes: [] u8;
}

// Takes the preview off the entity so that what is saved or copied has the values from before the
// timeline moved them. `timeline_resume_preview` puts the preview back; the list is in temporary storage.
timeline_suspend_preview :: (ed: *Editor) -> [] Previewed_Component {
    timeline := *ed.timeline;
    world := *ed.game.world;
    previewed: [..] Previewed_Component;
    previewed.allocator = temp;

    if !timeline.captured || !alive(world, timeline.entity) return previewed;

    for track: timeline.clip.tracks {
        component := resolve_property(track.target).component;
        pointer := component_pointer(world, timeline.entity, component);

        if !pointer continue;

        bytes := NewArray(component_registry[component].size, u8,, temp);

        memcpy(bytes.data, pointer, bytes.count);
        array_add(*previewed, .{ component, bytes });
    }

    write_rest(ed);

    return previewed;
}

// Puts back what `timeline_suspend_preview` took off.
timeline_resume_preview :: (ed: *Editor, previewed: [] Previewed_Component) {
    for previewed {
        pointer := component_pointer(*ed.game.world, ed.timeline.entity, it.component);
        if pointer memcpy(pointer, it.bytes.data, it.bytes.count);
    }
}

// Moves the playhead and writes every track's value at that time into the entity. Returns how many
// properties were written.
timeline_scrub :: (ed: *Editor, time: float) -> s64 {
    timeline := *ed.timeline;
    timeline.time = max(time, 0);

    if !alive(*ed.game.world, timeline.entity) return 0;

    timeline_capture(ed);
    written := apply_property_clip(*ed.game.world, timeline.entity, *timeline.clip, timeline.time);

    update_world_matrices(*ed.game.world);
    bump_values(ed);

    return written;
}

// Advances a playing timeline by `dt` seconds (the editor frame calls this).
timeline_tick :: (ed: *Editor, dt: float) {
    timeline := *ed.timeline;
    if !timeline.playing return;

    duration := timeline.clip.duration;
    t := timeline.time + dt * timeline.speed;

    if duration > 0 && t > duration {
        if timeline.looping {
            t -= duration * floor(t / duration);
        } else {
            t = duration;
            timeline.playing = false;
        }
    }

    timeline_scrub(ed, t);
}

// Points the timeline at an entity. What the tracks drove is put back first. With nothing unsaved,
// the tracks become those of the entity's `Property_Animator` clip.
timeline_set_entity :: (ed: *Editor, e: Entity) {
    timeline := *ed.timeline;
    if timeline.entity == e return;

    timeline_restore(ed);
    timeline.entity = e;

    if timeline.dirty return;

    pool := asset_pool(*ed.game.assets, Property_Clip);
    animator: *Property_Animator;

    if alive(*ed.game.world, e) animator = get(*ed.game.world, e, Property_Animator);

    clip: *Property_Clip;
    if animator clip = get(pool, animator.clip);

    // Tracks that came from no asset stay, to be keyed on another entity.
    if !clip && !timeline.path.count return;

    release_asset(*timeline.clip);
    timeline.clip = .{};
    free(timeline.path);
    timeline.path = "";
    timeline.selected_track = -1;
    timeline.selected_key = -1;
    timeline.time = 0;

    if clip {
        copy_tracks(clip, *timeline.clip);
        timeline.path = copy_string(name_of(pool, animator.clip));
        timeline.looping = clip.looping;
    }

    bump_structure(ed);
}

// The property paths that can get a track on an entity: every number, bool and enum of its
// components, plus Euler angles for quaternions. In temporary storage.
animatable_paths :: (world: *World, e: Entity) -> [..] string {
    paths: [..] string;
    paths.allocator = temp;

    for ref: components_of(world, e) {
        if ref.info.flags & .HIDDEN continue;

        fields := struct_fields(ref.info.info,, temp);

        for field: fields {
            path := tprint("%.%", ref.info.name, field.name);

            if field.kind == {
                case .FLOAT; #through;
                case .INT; #through;
                case .BOOL; #through;
                case .ENUM;
                    array_add(*paths, path);
                case .QUATERNION;
                    array_add(*paths, tprint("%.euler.x", path));
                    array_add(*paths, tprint("%.euler.y", path));
                    array_add(*paths, tprint("%.euler.z", path));
                case .VECTOR2; #through;
                case .VECTOR3; #through;
                case .VECTOR4; #through;
                case .COLOR;
                    count := 4;
                    if field.kind == .VECTOR2 count = 2;
                    if field.kind == .VECTOR3 count = 3;

                    names := ifx field.kind == .COLOR then string.["r", "g", "b", "a"] else string.["x", "y", "z", "w"];
                    for 0..count - 1 array_add(*paths, tprint("%.%", path, names[it]));
                case; // strings, references and headers do not animate
            }
        }
    }

    return paths;
}

// Saves the timeline's tracks as a `.anim` file under the asset root and puts a
// `Property_Animator` with that clip on the entity. `path` is relative to the root; without one the
// clip keeps the file it came from, or gets `animations/<entity>.anim`. Returns false (after logging
// why) when the entity is gone or the file cannot be written.
timeline_commit :: (ed: *Editor, path := "") -> bool {
    timeline := *ed.timeline;
    world := *ed.game.world;
    assets := *ed.game.assets;

    if !alive(world, timeline.entity) return false;

    root := ifx assets.root.count then assets.root else ".";
    target := path;

    if !target.count && ends_with(timeline.path, ".anim") target = timeline.path;

    if !target.count {
        name := get(world, timeline.entity, Name);
        stem := ifx name && name.text.count then name.text else "clip";
        target = tprint("animations/%", unique_path(Fs.join(root, "animations"), stem, "anim"));
    }

    clip: Property_Clip;

    defer release_asset(*clip);
    copy_tracks(*timeline.clip, *clip);
    clip.looping = timeline.looping;

    full := Fs.join(root, target);
    failure := Fs.make_dir(Fs.parent(full), parents = true);

    if !Fs.failed(failure) failure = Fs.write_text(full, encode_property_clip(*clip,, temp));

    if Fs.failed(failure) {
        log("cannot save the clip '%': %", full, Fs.describe(failure), level = .WARNING);
        return false;
    }

    // Loading it back keeps the handles that already name this file.
    if !load_asset_file(assets, asset_type(Property_Clip), target) return false;

    handle := find(asset_pool(assets, Property_Clip), target);

    saved := copy_string(target);

    free(timeline.path);
    timeline.path = saved;
    timeline.dirty = false;

    // The game needs the animation library to play it.
    enable_animation(ed.game);

    info := component_info(Property_Animator);

    begin_group_named(ed, "Save clip");
    defer end_group(ed);

    add_component_cmd(ed, timeline.entity, info);

    fields := struct_fields(info.info,, temp);
    where := component_target(timeline.entity, info.id);

    set_field_bytes(ed, where, find_field(fields, "clip").*, bytes_of(*handle));

    browser_refresh(ed);

    return true;
}

#scope_file

// Writes the captured values into the entity.
write_rest :: (ed: *Editor) {
    timeline := *ed.timeline;

    for track, index: timeline.clip.tracks {
        if index >= timeline.rest.count break;
        write_property(*ed.game.world, timeline.entity, resolve_property(track.target), timeline.rest[index]);
    }
}

// Appends a copy of every track of `from` to `to`.
copy_tracks :: (from: *Property_Clip, to: *Property_Clip) {
    for track: from.tracks {
        added := add_track(to, track.target);
        for key: track.curve.keys array_add(*added.curve.keys, key);
    }

    update_clip_duration(to);
}
