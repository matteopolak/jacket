// Ours: a mapping line with half or inverted axes is read, with those entries left out.
#import "Basic";
M :: #import "Gamepad/SDL_Input_Map";

main :: () {
    for string.["leftx:+a2", "+lefty:a1", "leftx:a1~", "-leftx:-a1~"] {
        mapping, ok := M.parse_gamepad_mapping_string(tprint("guid,name,a:b0,%,b:b1", it));

        assert(ok && mapping.mappings.count == 2, "%: %", it, mapping.mappings.count);
    }

    _, ok := M.parse_gamepad_mapping_string("guid,name,leftx:+");

    assert(!ok);
    print("ok\n");
}

//= stdout
//| ok
