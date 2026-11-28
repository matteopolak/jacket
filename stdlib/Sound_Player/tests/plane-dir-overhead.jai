// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// A source straight above or below the listener has no horizontal direction.
#import "Basic";
#import "Math";
#import "Sound_Player";

main :: () {
    stream: Sound_Stream;
    stream.user_flags |= .SPATIALIZED;
    update_listener(.{ 1, 2, 3 }, Quaternion.{});

    for height: float.[5, -5, 0.5] {
        stream.position = .{ 1, 2, 3 + height };
        direction := get_plane_dir(*stream, stream.position);

        assert(direction.x == 0 && direction.y == 0, "overhead direction is the zero vector, not NaN");
    }

    // The zero vector pans to the center of a stereo pair.
    scale: Scale_Mapping;

    accum_scale_target_2_source_mono(*stream, get_plane_dir(*stream, stream.position), 1, *scale);
    left := scale.source_scale_for_this_output_index[0];
    right := scale.source_scale_for_this_output_index[1];

    assert(is_finite(left) && left > 0 && left == right);
    print("ok\n");
}
