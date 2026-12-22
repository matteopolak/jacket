// Property clips as files (`.anim`): JSON beside the game's other assets, so a clip made in the
// editor's timeline is there when the project is opened again.
//
// ```json
// { "format": "jacket-animation", "version": 1, "duration": 2, "looping": true,
//   "tracks": [ { "target": "Light.intensity",
//                 "keys": [ { "time": 0, "value": 1, "in_tangent": 0, "out_tangent": 0,
//                             "interpolation": "LINEAR" } ] } ] }
// ```
//
// A clip's name is its path relative to the asset root ("animations/door.anim"), which is how a
// scene names it: loading a scene reads the clips it names.

// The clip as the text of a `.anim` file (allocated with the current allocator).
//
// ```jai
// clip: Property_Clip;
// defer release_asset(*clip);
// add_key(*add_track(*clip, "Light.intensity").curve, 0, 2);
// text := encode_property_clip(*clip);
// defer Basic.free(text.data);
// back: Property_Clip;
// defer release_asset(*back);
// assert(decode_property_clip(text, *back) && back.tracks[0].curve.keys[0].value == 2);
// ```
encode_property_clip :: (clip: *Property_Clip) -> string {
    file := Clip_File.{ format = CLIP_FORMAT, version = CLIP_VERSION, duration = clip.duration, looping = clip.looping };
    file.tracks.allocator = temp;

    for clip.tracks array_add(*file.tracks, .{ it.target, it.curve.keys });

    return Json.to_json(file, pretty = true);
}

// Reads the text of a `.anim` file into an empty clip. False (and a log line saying why) when it is
// not one; the clip is then left empty.
decode_property_clip :: (text: string, clip: *Property_Clip) -> bool {
    caller := context.allocator;

    push_allocator(temp);

    file, error := Json.from_json(Clip_File, text, .{ missing_fields_default = true });

    if error.kind != .NONE {
        log("animation clip: %", Json.error_text(error), level = .WARNING);
        return false;
    }

    if file.format != CLIP_FORMAT || file.version > CLIP_VERSION {
        log("animation clip: not a % file of version % or older", CLIP_FORMAT, CLIP_VERSION, level = .WARNING);
        return false;
    }

    push_allocator(caller);

    clip.duration = file.duration;
    clip.looping = file.looping;

    for track: file.tracks {
        added := add_track(clip, track.target);

        for key: track.keys {
            at := add_key(*added.curve, key.time, key.value, key.interpolation);

            added.curve.keys[at].in_tangent = key.in_tangent;
            added.curve.keys[at].out_tangent = key.out_tangent;
        }
    }

    return true;
}

#scope_file

Basic :: #import "Basic";
Json :: #import "Extensions/Json";

CLIP_FORMAT :: "jacket-animation";
CLIP_VERSION :: 1;

Clip_File :: struct {
    format: string;
    version: s64;
    duration: float;
    looping: bool;
    tracks: [..] Clip_File_Track;
}

Clip_File_Track :: struct {
    target: string;
    keys: [..] Curve_Key;
}
