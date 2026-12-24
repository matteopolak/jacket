// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs the native SDL library, which has no binding for Android, iOS or wasm")
// Ours: a held binding lasts until its key or a modifier it needs is released, whatever else is pressed meanwhile
#import "Basic";
Env_Output :: #import "Extensions/System";
F :: #import "File";
I :: #import "Input";
K :: #import "Keymap";

held: int;

hold :: (down: bool) {
    held += ifx down then 1 else -1;
}

map: K.Keymap;

main :: () {
    K.add_proc(*map, "hold", hold);
    path := sprint("%/keymap-hold.txt", Env_Output.output_directory());

    assert(F.write_entire_file(path, "[1]\nShift hold\nw hold\nC-d hold\n"));
    assert(K.load_from_file(*map, "keys", path));

    // A modifier bound by itself, with another key pressed and released under it.
    key(.SHIFT, true, .{});
    key(letter("Q"), true, shift());
    key(letter("Q"), false, shift());
    assert(held == 1, "Shift was let go by another key's release");
    key(.SHIFT, false, shift());
    assert(held == 0);

    // A plain key, with a modifier joining it.
    key(letter("W"), true, .{});
    key(.SHIFT, true, .{});
    key(.SHIFT, false, shift());
    assert(held == 1, "W was let go by Shift's release");
    key(letter("W"), false, .{});
    assert(held == 0);

    // A chord ends when the modifier it needs is released first.
    key(.CTRL, true, .{});
    key(letter("D"), true, control());
    assert(held == 1);
    key(.CTRL, false, control());
    assert(held == 0, "C-d survived the release of Control");
    print("ok\n");
}

letter :: (name: string) -> I.Key_Code {
    return cast(I.Key_Code) name[0];
}

shift :: () -> I.Event.Modifier_Flags {
    flags: I.Event.Modifier_Flags;
    flags.shift_pressed = true;
    return flags;
}

control :: () -> I.Event.Modifier_Flags {
    flags: I.Event.Modifier_Flags;
    flags.ctrl_pressed = true;
    return flags;
}

key :: (code: I.Key_Code, down: bool, flags: I.Event.Modifier_Flags) {
    event: I.Event;
    event.type = .KEYBOARD;
    event.key_code = code;
    event.key_pressed = ifx down then cast(u32) 1 else 0;
    event.modifier_flags = flags;
    K.keymap_handle_event(map, event);
}

//= stdout
//| ok
//= exit 0
