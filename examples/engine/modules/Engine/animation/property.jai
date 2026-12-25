// Property animation: curves of keys that drive any numeric member of any component of an entity.
//
// A `Property_Track` names its target as `"Component.member.path"`: `"Light.intensity"`,
// `"Transform.position.y"`, `"Light.color.r"`. The path is resolved once through type info into a
// byte offset, so playing a track is one write. Tracks write floats, integers (rounded), bools
// (value above 0.5) and enums by number. A quaternion member is animated through Euler degrees:
// `"Transform.rotation.euler.y"` sets the yaw and keeps pitch and roll.
//
// A `Property_Clip` holds tracks, a `Property_Animator` component plays one clip on its entity.
// The editor's timeline draws and edits `Curve`s with the helpers below.

Property_Clip_Handle :: Handle(Property_Clip);

// How a curve goes from one key to the next.
Key_Interp :: enum u8 {
    CONSTANT; // hold this key's value until the next key
    LINEAR;
    BEZIER; // cubic Bezier whose handles are the key's out tangent and the next key's in tangent
}

// A key of a curve. Tangents are slopes (value per second).
Curve_Key :: struct {
    time: float;
    value: float;
    in_tangent: float;
    out_tangent: float;
    interpolation := Key_Interp.LINEAR; // from this key to the next
}

// A function of time made of keys sorted by time. Before the first key and after the last it holds
// their values.
Curve :: struct {
    keys: [..] Curve_Key;
}

// The extent of a curve, for the editor to fit its view.
Curve_Bounds :: struct {
    min_time: float;
    max_time: float;
    min_value: float;
    max_value: float;
}

// Frees a curve's keys.
release_curve :: (curve: *Curve) {
    array_free(curve.keys);
}

// The curve's value at time `t`.
//
// ```jai
// curve: Curve;
// defer release_curve(*curve);
// add_key(*curve, 0, 0);
// add_key(*curve, 2, 10);
// assert(evaluate(*curve, 1) == 5);
// assert(evaluate(*curve, -1) == 0 && evaluate(*curve, 5) == 10);
// ```
evaluate :: (curve: *Curve, t: float) -> float {
    n := curve.keys.count;
    if n == 0 return 0;
    if t <= curve.keys[0].time return curve.keys[0].value;
    if t >= curve.keys[n - 1].time return curve.keys[n - 1].value;

    low: s64 = 0;
    high := n - 1;

    while high - low > 1 {
        mid := (low + high) / 2;
        if curve.keys[mid].time <= t low = mid;
        else high = mid;
    }

    a := curve.keys[low];
    b := curve.keys[low + 1];
    span := b.time - a.time;

    if span <= 0.0000001 return b.value;

    s := (t - a.time) / span;

    if a.interpolation == {
        case .CONSTANT; return a.value;
        case .LINEAR; return a.value + (b.value - a.value) * s;
        case .BEZIER;
            // Handles a third of the way along in time put x(s) linear, so the curve is a Hermite
            // spline in s: the Bezier control values follow from the slopes.
            c1 := a.value + a.out_tangent * span / 3;
            c2 := b.value - b.in_tangent * span / 3;
            u := 1 - s;

            return u * u * u * a.value + 3 * u * u * s * c1 + 3 * u * s * s * c2 + s * s * s * b.value;
    }

    return a.value;
}

// The time and value range of a curve, including the overshoot of Bezier segments. An empty curve
// is all zeros.
//
// ```jai
// curve: Curve;
// defer release_curve(*curve);
// add_key(*curve, 1, -2);
// add_key(*curve, 3, 6);
// b := curve_bounds(*curve);
// assert(b.min_time == 1 && b.max_time == 3 && b.min_value == -2 && b.max_value == 6);
// ```
curve_bounds :: (curve: *Curve) -> Curve_Bounds {
    bounds: Curve_Bounds;
    n := curve.keys.count;

    if n == 0 return bounds;

    bounds.min_time = curve.keys[0].time;
    bounds.max_time = curve.keys[n - 1].time;
    bounds.min_value = curve.keys[0].value;
    bounds.max_value = bounds.min_value;

    for key: curve.keys {
        bounds.min_value = min(bounds.min_value, key.value);
        bounds.max_value = max(bounds.max_value, key.value);

        if key.interpolation == .BEZIER && it_index + 1 < n {
            span := curve.keys[it_index + 1].time - key.time;

            for step: 1..15 {
                v := evaluate(curve, key.time + span * cast(float) step / 16);
                bounds.min_value = min(bounds.min_value, v);
                bounds.max_value = max(bounds.max_value, v);
            }
        }
    }

    return bounds;
}

// Adds a key, keeping the keys sorted by time (a key at an existing time goes after it). Returns
// the key's index.
add_key :: (curve: *Curve, time: float, value: float, interpolation := Key_Interp.LINEAR) -> s64 {
    at := curve.keys.count;
    while at > 0 && curve.keys[at - 1].time > time at -= 1;

    array_insert_at(*curve.keys, .{ time = time, value = value, interpolation = interpolation }, at);
    return at;
}

// Removes key `index`.
remove_key :: (curve: *Curve, index: s64) {
    if index >= 0 && index < curve.keys.count array_ordered_remove_by_index(*curve.keys, index);
}

// Moves a key to a new time and value, re-sorting if it passed a neighbour. Returns its new index.
//
// ```jai
// curve: Curve;
// defer release_curve(*curve);
// add_key(*curve, 0, 0);
// add_key(*curve, 1, 1);
// i := move_key(*curve, 0, 2, 5);
// assert(i == 1 && curve.keys[1].value == 5);
// ```
move_key :: (curve: *Curve, index: s64, time: float, value: float) -> s64 {
    key := curve.keys[index];
    key.time = time;
    key.value = value;

    array_ordered_remove_by_index(*curve.keys, index);

    at := curve.keys.count;
    while at > 0 && curve.keys[at - 1].time > time at -= 1;

    array_insert_at(*curve.keys, key, at);

    return at;
}

// Sets a key's tangents and makes its segment a Bezier.
set_key_tangents :: (curve: *Curve, index: s64, in_tangent: float, out_tangent: float) {
    curve.keys[index].in_tangent = in_tangent;
    curve.keys[index].out_tangent = out_tangent;
    curve.keys[index].interpolation = .BEZIER;
}

// Sets every key's tangents to the slope between its neighbours (a smooth curve through the keys)
// and makes all segments Bezier.
smooth_curve :: (curve: *Curve) {
    n := curve.keys.count;

    for *key: curve.keys {
        slope := 0.0;

        if n > 1 {
            a := curve.keys[max(it_index - 1, 0)];
            b := curve.keys[min(it_index + 1, n - 1)];
            if b.time > a.time slope = (b.value - a.value) / (b.time - a.time);
        }

        key.in_tangent = slope;
        key.out_tangent = slope;
        key.interpolation = .BEZIER;
    }
}

// What the leaf of a property path is, so a value can be written into it.
Property_Leaf :: enum u8 {
    FLOAT32;
    FLOAT64;
    INT8;
    INT16;
    INT32;
    INT64;
    UINT8;
    UINT16;
    UINT32;
    UINT64;
    BOOL;
    EULER_PITCH; // degrees, on a quaternion
    EULER_YAW;
    EULER_ROLL;
}

// A resolved property path: where in which component to write what.
Property_Binding :: struct {
    valid: bool;
    component: s32;
    offset: s64;
    leaf: Property_Leaf;
    registry_size: s64; // components known when it was resolved; a failed lookup retries when more appear
}

// One animated property: its target path and the curve of its value over time.
Property_Track :: struct {
    target: string; // "Component.member.path", interned
    curve: Curve;
    binding: Property_Binding;
}

// A set of tracks, played together by a `Property_Animator`.
Property_Clip :: struct {
    duration: float;
    looping: bool;
    tracks: [..] Property_Track;
}

// Plays a property clip on its own entity.
Property_Animator :: struct {
    clip: Property_Clip_Handle;
    time: float;
    speed: float = 1; @range(0,4)
    playing: bool = true;
}

// Frees a property clip.
release_asset :: (clip: *Property_Clip) {
    for *clip.tracks release_curve(*it.curve);
    array_free(clip.tracks);
    clip.* = .{};
}

// Adds a track for `target` and returns it, to add keys to. Keys added later extend the clip's
// duration once `update_clip_duration` runs.
//
// ```jai
// clip: Property_Clip;
// defer release_asset(*clip);
// track := add_track(*clip, "Light.intensity");
// add_key(*track.curve, 0, 1);
// add_key(*track.curve, 2, 5);
// update_clip_duration(*clip);
// assert(clip.duration == 2);
// ```
add_track :: (clip: *Property_Clip, target: string) -> *Property_Track {
    array_add(*clip.tracks, .{ target = intern(target) });
    return *clip.tracks[clip.tracks.count - 1];
}

// Sets the clip's duration to the time of the last key of any track.
update_clip_duration :: (clip: *Property_Clip) {
    clip.duration = 0;

    for clip.tracks {
        if it.curve.keys.count clip.duration = max(clip.duration, it.curve.keys[it.curve.keys.count - 1].time);
    }
}

// Resolves `"Component.member.path"` through type info. The component must have been used in the
// program already (registered), which spawning one does.
//
// ```jai
// game := create_game(.{ window = false, threads = 0 });
// defer destroy_game(game);
// spawn_with(*game.world, Light.{});
// b := resolve_property("Light.intensity");
// assert(b.valid && b.leaf == .FLOAT32);
// assert(!resolve_property("Light.nope").valid);
// ```
resolve_property :: (target: string) -> Property_Binding {
    binding: Property_Binding;
    binding.registry_size = component_registry.count;

    storage: [8] string;
    parts: [] string = storage;
    parts.count = split_path(target, storage);
    if parts.count < 2 return binding;

    entry := find_component(parts[0]);
    if !entry return binding;

    binding.component = entry.id;
    info := entry.info;
    type: *Type_Info;
    euler := false;

    for 1..parts.count - 1 {
        part := parts[it];

        if euler {
            // After `.euler`: x, y or z.
            if part == "x" binding.leaf = .EULER_PITCH;
            else if part == "y" binding.leaf = .EULER_YAW;
            else if part == "z" binding.leaf = .EULER_ROLL;
            else return binding;

            binding.valid = it == parts.count - 1;

            return binding;
        }

        if !info return binding;

        if part == "euler" && type == cast(*Type_Info) Quat {
            euler = true;
            continue;
        }

        member := find_member(info, part);
        if !member return binding;

        binding.offset += member.offset_in_bytes;
        type = member.type;
        info = ifx type.type == .STRUCT then cast(*Type_Info_Struct) type else null;
    }

    if !type || euler return binding;

    if type.type == {
        case .FLOAT; binding.leaf = ifx type.runtime_size == 8 then Property_Leaf.FLOAT64 else .FLOAT32;
        case .BOOL; binding.leaf = .BOOL;
        case .INTEGER; binding.leaf = integer_leaf(cast(*Type_Info_Integer) type);
        case .ENUM; binding.leaf = integer_leaf((cast(*Type_Info_Enum) type).internal_type);
        case; return binding;
    }

    binding.valid = true;

    return binding;
}

// Writes `value` into the property of an entity's component, as the binding says. Integers and enums take
// the nearest value their type can hold, so a smooth curve may overshoot its keys. Returns false if the
// entity does not have the component.
write_property :: (world: *World, entity: Entity, binding: Property_Binding, value: float) -> bool {
    base := component_pointer(world, entity, binding.component);
    if !base return false;

    p := base + binding.offset;

    if binding.leaf == {
        case .FLOAT32; (cast(*float32) p).* = value;
        case .FLOAT64; (cast(*float64) p).* = value;
        case .INT8; (cast(*s8) p).* = nearest_integer(value, S8_MIN, S8_MAX);
        case .INT16; (cast(*s16) p).* = nearest_integer(value, S16_MIN, S16_MAX);
        case .INT32; (cast(*s32) p).* = nearest_integer(value, S32_MIN, S32_MAX);
        case .INT64; (cast(*s64) p).* = nearest_integer(value, S64_MIN, S64_MAX);
        case .UINT8; (cast(*u8) p).* = nearest_integer(value, cast(u8) 0, U8_MAX);
        case .UINT16; (cast(*u16) p).* = nearest_integer(value, cast(u16) 0, U16_MAX);
        case .UINT32; (cast(*u32) p).* = nearest_integer(value, cast(u32) 0, U32_MAX);
        case .UINT64; (cast(*u64) p).* = nearest_integer(value, cast(u64) 0, U64_MAX);
        case .BOOL; (cast(*bool) p).* = value > 0.5;
        case .EULER_PITCH; #through;
        case .EULER_YAW; #through;
        case .EULER_ROLL;
            q := cast(*Quat) p;
            pitch, yaw, roll := quat_to_euler(q.*);
            radians_value := radians(value);

            if binding.leaf == .EULER_PITCH pitch = radians_value;
            else if binding.leaf == .EULER_YAW yaw = radians_value;
            else roll = radians_value;

            q.* = quat_euler(pitch, yaw, roll);
    }

    return true;
}

// Evaluates every track of `clip` at `time` and writes the values into the entity's components
// (resolving paths on first use). Returns how many values were written. The editor calls this to
// scrub a timeline in edit mode.
apply_property_clip :: (world: *World, entity: Entity, clip: *Property_Clip, time: float) -> s64 {
    written: s64;

    for *track: clip.tracks {
        if !track.binding.valid && track.binding.registry_size != component_registry.count {
            track.binding = resolve_property(track.target);
        }

        if !track.binding.valid || track.curve.keys.count == 0 continue;
        if write_property(world, entity, track.binding, evaluate(*track.curve, time)) written += 1;
    }

    return written;
}

// Plays every `Property_Animator`: the `property animation` system.
update_property_animation :: (game: *Game) {
    lib := animation_library(game);
    if !lib return;

    dt := game.time.dt;
    written: s64;

    for view: query(*game.world, .[Property_Animator]) {
        animators := column(view, Property_Animator);
        list := entities(view);

        for *animator: animators {
            clip := get(*lib.assets.property_clips, animator.clip);
            if !clip continue;

            if animator.playing {
                animator.time += dt * animator.speed;

                if clip.looping && clip.duration > 0 {
                    animator.time -= clip.duration * floor(animator.time / clip.duration);
                } else if animator.time >= clip.duration {
                    animator.time = clip.duration;
                    animator.playing = false;
                }
            }

            written += apply_property_clip(*game.world, list[it_index], clip, animator.time);
        }
    }

    lib.stats.property_values_written += written;
}

#scope_file

#import "Math";
#import "String";

// Splits `a.b.c` into at most `parts.count` pieces; returns how many.
split_path :: (text: string, parts: [] string) -> s64 {
    n: s64;
    start: s64;

    for 0..text.count {
        if it < text.count && text[it] != #char "." continue;
        if n >= parts.count return n;

        parts[n] = slice(text, start, it - start);
        n += 1;
        start = it + 1;
    }

    return n;
}

// The integer nearest to `value` from `low` to `high`, the ends of its type.
nearest_integer :: (value: float, low: $T, high: T) -> T {
    rounded := floor(cast(float64) value + 0.5);

    // As float64 the ends of the 64-bit types round up to a value outside them, so equal is too much already.
    if rounded >= cast(float64) high return high;
    if rounded > cast(float64) low return cast(T) rounded;

    return low;
}

integer_leaf :: (info: *Type_Info_Integer) -> Property_Leaf {
    if info.signed {
        if info.runtime_size == 1 return .INT8;
        if info.runtime_size == 2 return .INT16;
        if info.runtime_size == 4 return .INT32;
        return .INT64;
    }

    return unsigned_leaf(info.runtime_size);
}

unsigned_leaf :: (size: s64) -> Property_Leaf {
    if size == 1 return .UINT8;
    if size == 2 return .UINT16;
    if size == 4 return .UINT32;
    return .UINT64;
}
