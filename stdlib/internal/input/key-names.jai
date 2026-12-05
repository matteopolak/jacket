#import "Input";
Gamepad :: #import "Gamepad";
Unicode :: #import "Unicode";

// Finds the key that `text` names: one of the names in the key tables, or a single character.
//
// Letters are upper-cased, so `a` and `A` name the same key. Returns false, and `.UNKNOWN`, for any other text.
key_for_name :: (text: string) -> bool, Key_Code {
    for entry: KEYBOARD_NAMES if entry.name == text return true, entry.key;

    for entry: GAMEPAD_NAMES if entry.name == text return true, gamepad_key(entry.code);

    code, length, status := Unicode.character_utf8_to_utf32(text.data, text.count, true);
    if status != .CONVERSION_OK || length != text.count || length == 0 return false, .UNKNOWN;

    if code >= #char "a" && code <= #char "z" code -= 32;

    return true, cast(Key_Code) code;
}

// The text that names `key`, and whether the caller owns it and has to free it.
//
// A key in the tables gives its table name, which is not owned. Any other key gives the character it stands for, in a new string.
name_for_key :: (key: Key_Code) -> string, bool {
    for entry: KEYBOARD_NAMES if entry.key == key return entry.name, false;

    for entry: GAMEPAD_NAMES if gamepad_key(entry.code) == key return entry.name, false;

    return Unicode.character_utf32_to_utf8(cast(u32) key), true;
}

#scope_file

Keyboard_Name :: struct {
    name: string;
    key: Key_Code;
}

Gamepad_Name :: struct {
    name: string;
    code: Gamepad.Gamepad_Code;
}

gamepad_key :: (code: Gamepad.Gamepad_Code) -> Key_Code {
    return cast(Key_Code) (cast(u32) Key_Code.GAMEPAD_0_BEGIN + cast(u32) code);
}

KEYBOARD_NAMES :: Keyboard_Name.[
    .{ "F1", .F1 }, .{ "F2", .F2 }, .{ "F3", .F3 }, .{ "F4", .F4 }, .{ "F5", .F5 }, .{ "F6", .F6 },
    .{ "F7", .F7 }, .{ "F8", .F8 }, .{ "F9", .F9 }, .{ "F10", .F10 }, .{ "F11", .F11 }, .{ "F12", .F12 },
    .{ "ArrowUp", .ARROW_UP }, .{ "ArrowDown", .ARROW_DOWN }, .{ "ArrowLeft", .ARROW_LEFT }, .{ "ArrowRight", .ARROW_RIGHT },
    .{ "MouseLeft", .MOUSE_BUTTON_LEFT }, .{ "MouseRight", .MOUSE_BUTTON_RIGHT }, .{ "MouseMiddle", .MOUSE_BUTTON_MIDDLE },
    .{ "MouseWheelUp", .MOUSE_WHEEL_UP }, .{ "MouseWheelDown", .MOUSE_WHEEL_DOWN },
    .{ "Delete", .DELETE }, .{ "Insert", .INSERT }, .{ "End", .END }, .{ "Home", .HOME }, .{ "Backspace", .BACKSPACE },
    .{ "PrintScreen", .PRINT_SCREEN }, .{ "Pause", .PAUSE }, .{ "PageUp", .PAGE_UP }, .{ "PageDown", .PAGE_DOWN },
    .{ "ScrollLock", .SCROLL_LOCK }, .{ "Enter", .ENTER }, .{ "Return", .ENTER }, .{ "Tab", .TAB }, .{ "Shift", .SHIFT },
    .{ "Alt", .ALT }, .{ "Control", .CTRL }, .{ "Space", .SPACEBAR }, .{ "ESC", .ESCAPE }, .{ "ENTER", .ENTER }, .{ "TAB", .TAB }
];

GAMEPAD_NAMES :: Gamepad_Name.[
    .{ "Gamepad_ArrowUp", .DPAD_UP }, .{ "Gamepad_ArrowDown", .DPAD_DOWN }, .{ "Gamepad_ArrowLeft", .DPAD_LEFT }, .{ "Gamepad_ArrowRight", .DPAD_RIGHT },
    .{ "Gamepad_Start", .START }, .{ "Gamepad_Back", .BACK },
    .{ "Gamepad_LShoulder", .LEFT_SHOULDER }, .{ "Gamepad_RShoulder", .RIGHT_SHOULDER },
    .{ "Gamepad_LTrigger", .LEFT_TRIGGER }, .{ "Gamepad_RTrigger", .RIGHT_TRIGGER },
    .{ "Gamepad_FaceDown", .FACE_DOWN }, .{ "Gamepad_FaceRight", .FACE_RIGHT }, .{ "Gamepad_FaceLeft", .FACE_LEFT }, .{ "Gamepad_FaceUp", .FACE_UP },
    .{ "Gamepad_LStickUp", .LEFT_STICK_UP }, .{ "Gamepad_LStickDown", .LEFT_STICK_DOWN }, .{ "Gamepad_LStickLeft", .LEFT_STICK_LEFT }, .{ "Gamepad_LStickRight", .LEFT_STICK_RIGHT },
    .{ "Gamepad_RStickUp", .RIGHT_STICK_UP }, .{ "Gamepad_RStickDown", .RIGHT_STICK_DOWN }, .{ "Gamepad_RStickLeft", .RIGHT_STICK_LEFT }, .{ "Gamepad_RStickRight", .RIGHT_STICK_RIGHT },
    .{ "Gamepad_LStickClick", .LEFT_STICK_CLICK }, .{ "Gamepad_RStickClick", .RIGHT_STICK_CLICK },
    .{ "Gamepad_A", .FACE_DOWN }, .{ "Gamepad_B", .FACE_RIGHT }, .{ "Gamepad_X", .FACE_LEFT }, .{ "Gamepad_Y", .FACE_UP }
];
