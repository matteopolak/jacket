// Input: keys, mouse and named actions, fed by whatever owns the window.
//
// The platform layer (a native window, the browser canvas, or the editor's viewport pane) calls
// `key_event`, `mouse_move`, `mouse_button` and `mouse_wheel`; games read `key_down`,
// `key_pressed`, `mouse_delta` and actions. Actions name what a key does (`bind(*input, "jump",
// .SPACE)`), so input can be rebound and replicated as intent rather than keys.

// A key, mouse button or controller button. Letters and digits are their ASCII codes. The `PAD_`
// buttons are named as on an Xbox pad and the Steam Deck: `PAD_A` is the bottom face button.
Key :: enum u16 {
    NONE :: 0;
    BACKSPACE :: 8;
    TAB :: 9;
    ENTER :: 13;
    ESCAPE :: 27;
    SPACE :: 32;
    _0 :: 48;
    _1 :: 49;
    _2 :: 50;
    _3 :: 51;
    _4 :: 52;
    _5 :: 53;
    _6 :: 54;
    _7 :: 55;
    _8 :: 56;
    _9 :: 57;
    A :: 65;
    B :: 66;
    C :: 67;
    D :: 68;
    E :: 69;
    F :: 70;
    G :: 71;
    H :: 72;
    I :: 73;
    J :: 74;
    K :: 75;
    L :: 76;
    M :: 77;
    N :: 78;
    O :: 79;
    P :: 80;
    Q :: 81;
    R :: 82;
    S :: 83;
    T :: 84;
    U :: 85;
    V :: 86;
    W :: 87;
    X :: 88;
    Y :: 89;
    Z :: 90;
    DELETE :: 127;
    UP :: 128;
    DOWN :: 129;
    LEFT :: 130;
    RIGHT :: 131;
    PAGE_UP :: 132;
    PAGE_DOWN :: 133;
    HOME :: 134;
    END :: 135;
    ALT :: 139;
    CTRL :: 140;
    SHIFT :: 141;
    SUPER :: 142;
    F1 :: 143;
    F2 :: 144;
    F3 :: 145;
    F4 :: 146;
    F5 :: 147;
    F6 :: 148;
    F7 :: 149;
    F8 :: 150;
    F9 :: 151;
    F10 :: 152;
    F11 :: 153;
    F12 :: 154;
    MOUSE_LEFT :: 168;
    MOUSE_MIDDLE :: 169;
    MOUSE_RIGHT :: 170;
    PAD_A :: 176;
    PAD_B :: 177;
    PAD_X :: 178;
    PAD_Y :: 179;
    PAD_BACK :: 180;
    PAD_GUIDE :: 181;
    PAD_START :: 182;
    PAD_LEFT_STICK :: 183;
    PAD_RIGHT_STICK :: 184;
    PAD_LEFT_SHOULDER :: 185;
    PAD_RIGHT_SHOULDER :: 186;
    PAD_UP :: 187;
    PAD_DOWN :: 188;
    PAD_LEFT :: 189;
    PAD_RIGHT :: 190;
    PAD_LEFT_TRIGGER :: 191;
    PAD_RIGHT_TRIGGER :: 192;
    COUNT :: 193;
}

// The first controller's sticks and triggers this frame. Its buttons are keys (`PAD_A`).
Pad_State :: struct {
    connected: bool;
    left_stick: Vec2; // each axis -1 to 1, x right and y up; zero inside the dead zone
    right_stick: Vec2;
    left_trigger: float; // 0 to 1
    right_trigger: float;
}

// A controller as a platform layer read it, for `pad_report`.
Pad_Reading :: struct {
    buttons: u32; // one bit for each button held, made by `pad_button`
    left_stick: Vec2; // as read, x right and y up
    right_stick: Vec2;
    left_trigger: float;
    right_trigger: float;
}

// One named action: up to four keys trigger it.
Action :: struct {
    name: string;
    keys: [4] Key;
}

// The state of every input this frame.
Input_State :: struct {
    down: [Key.COUNT] bool;
    pressed: [Key.COUNT] bool; // went down this frame
    released: [Key.COUNT] bool; // went up this frame
    mouse: Vec2; // pixels from the top left of the view
    mouse_delta: Vec2;
    wheel: float; // notches this frame, positive away from the user
    text: [..] u32; // characters typed this frame
    actions: [..] Action;
    has_focus := true;
    pad: Pad_State;
    pointer_locked: bool; // the game asked for relative mouse motion (an FPS camera)
}

// Records a key going down or up.
//
// ```jai
// input: Input_State;
// key_event(*input, .W, true);
// assert(key_down(*input, .W) && key_pressed(*input, .W));
// end_frame(*input);
// assert(key_down(*input, .W) && !key_pressed(*input, .W));
// ```
key_event :: (input: *Input_State, key: Key, down: bool) {
    if key >= .COUNT return;

    if down && !input.down[key] input.pressed[key] = true;
    if !down && input.down[key] input.released[key] = true;
    input.down[key] = down;
}

// Records the mouse moving to (`x`, `y`) in view pixels.
mouse_move :: (input: *Input_State, x: float, y: float) {
    input.mouse_delta += Vec2.{ x, y } - input.mouse;
    input.mouse = .{ x, y };
}

// Records relative mouse motion (pointer lock, or a viewport pane that reports deltas).
mouse_motion :: (input: *Input_State, dx: float, dy: float) {
    input.mouse_delta += .{ dx, dy };
}

// Records a mouse button.
mouse_button :: (input: *Input_State, button: Key, down: bool) {
    key_event(input, button, down);
}

// The bit of a `PAD_` button in `Pad_Reading.buttons`.
pad_button :: (button: Key) -> u32 {
    assert(button >= .PAD_A && button <= .PAD_RIGHT_TRIGGER);

    return cast(u32) 1 << (cast(u32) button - cast(u32) Key.PAD_A);
}

// Records what the controller does now. A trigger pulled a third of the way also counts as its button.
//
// ```jai
// input: Input_State;
// pad_report(*input, .{ buttons = pad_button(.PAD_A), left_stick = .{ 1, 0 } });
// assert(key_pressed(*input, .PAD_A) && input.pad.left_stick.x == 1);
// ```
pad_report :: (input: *Input_State, reading: Pad_Reading) {
    input.pad.connected = true;
    input.pad.left_stick = dead_zone(reading.left_stick);
    input.pad.right_stick = dead_zone(reading.right_stick);
    input.pad.left_trigger = reading.left_trigger;
    input.pad.right_trigger = reading.right_trigger;

    buttons := reading.buttons;

    if reading.left_trigger >= TRIGGER_PRESS buttons |= pad_button(.PAD_LEFT_TRIGGER);
    if reading.right_trigger >= TRIGGER_PRESS buttons |= pad_button(.PAD_RIGHT_TRIGGER);

    for cast(u32) Key.PAD_A..cast(u32) Key.PAD_RIGHT_TRIGGER {
        key := cast(Key) it;

        key_event(input, key, (buttons & pad_button(key)) != 0);
    }
}

// Records that there is no controller: its buttons are let go and its sticks rest.
pad_disconnected :: (input: *Input_State) {
    for cast(u32) Key.PAD_A..cast(u32) Key.PAD_RIGHT_TRIGGER key_event(input, cast(Key) it, false);

    input.pad = .{};
}

// Records wheel notches.
mouse_wheel :: (input: *Input_State, notches: float) {
    input.wheel += notches;
}

// Records a typed character.
text_input :: (input: *Input_State, character: u32) {
    array_add(*input.text, character);
}

// Clears what lasts one frame. The game calls it after its systems ran.
end_frame :: (input: *Input_State) {
    for *input.pressed it.* = false;
    for *input.released it.* = false;

    input.mouse_delta = .{};
    input.wheel = 0;
    input.text.count = 0;
}

// Lets every key go (the window lost focus).
release_all :: (input: *Input_State) {
    for *input.down {
        if it.* input.released[it_index] = true;
        it.* = false;
    }
}

// Whether the key is held.
key_down :: inline (input: *Input_State, key: Key) -> bool {
    return input.down[key];
}

// Whether the key went down this frame.
key_pressed :: inline (input: *Input_State, key: Key) -> bool {
    return input.pressed[key];
}

// Whether the key went up this frame.
key_released :: inline (input: *Input_State, key: Key) -> bool {
    return input.released[key];
}

// Binds keys to a named action (adding to any keys it has).
//
// ```jai
// input: Input_State;
// bind(*input, "jump", .SPACE, .W);
// key_event(*input, .W, true);
// assert(action_pressed(*input, "jump"));
// ```
bind :: (input: *Input_State, action: string, keys: ..Key) {
    a := find_action(input, action);

    if !a {
        array_add(*input.actions, .{ name = intern(action) });
        a = *input.actions[input.actions.count - 1];
    }

    for key: keys for *slot : a.keys if slot.* == .NONE || slot.* == key {
        slot.* = key;
        break;
    }
}

// Whether any key of the action is held.
action_down :: (input: *Input_State, action: string) -> bool {
    a := find_action(input, action);
    if !a return false;
    for a.keys if it != .NONE && input.down[it] return true;
    return false;
}

// Whether any key of the action went down this frame.
action_pressed :: (input: *Input_State, action: string) -> bool {
    a := find_action(input, action);
    if !a return false;
    for a.keys if it != .NONE && input.pressed[it] return true;
    return false;
}

// A -1..1 axis from two keys (`axis(*input, .A, .D)` is left/right).
axis :: (input: *Input_State, negative: Key, positive: Key) -> float {
    v := 0.0;
    if input.down[negative] v -= 1;
    if input.down[positive] v += 1;
    return v;
}

// The usual WASD movement as a 2D vector (x right, y forward), not normalized. A controller's left
// stick moves the same way; each axis stays within -1 to 1.
wasd :: (input: *Input_State) -> Vec2 {
    x := axis(input, .A, .D) + input.pad.left_stick.x;
    y := axis(input, .S, .W) + input.pad.left_stick.y;

    return .{ clamp(x, -1, 1), clamp(y, -1, 1) };
}

// Releases the action and text arrays.
free :: (input: *Input_State) {
    array_free(input.text);
    array_free(input.actions);
}

#scope_file

// How far a stick moves before it counts: worn sticks do not rest at zero.
STICK_DEAD_ZONE :: 0.15;
TRIGGER_PRESS :: 0.33;

// Zero inside the dead zone, and from there the rest of the travel scaled back to 0 to 1.
dead_zone :: (stick: Vec2) -> Vec2 {
    length := sqrt(stick.x * stick.x + stick.y * stick.y);

    if length <= STICK_DEAD_ZONE return .{};

    scale := min((length - STICK_DEAD_ZONE) / (1 - STICK_DEAD_ZONE), 1) / length;

    return .{ stick.x * scale, stick.y * scale };
}

find_action :: (input: *Input_State, name: string) -> *Action {
    for *input.actions if it.name == name return it;
    return null;
}
