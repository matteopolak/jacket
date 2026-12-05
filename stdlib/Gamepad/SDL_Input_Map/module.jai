// Parses SDL game controller mapping strings, the `guid,name,a:b0,leftx:a0,...` lines of the SDL
// controller database.
//
// `parse_gamepad_mapping_string` turns one line into an `SDL_Gamepad_Mapping`; free it with `deinit`.
//
// ```jai
// mapping, ok := parse_gamepad_mapping_string("030000005e040000,Pad,a:b0,leftx:a0,dpup:h0.1,platform:Mac OS X");
// assert(ok && mapping.name == "Pad" && mapping.mappings.count == 3);
// assert(mapping.mappings[0].target == .A && mapping.mappings[0].type == .BUTTON);
// deinit(mapping);
// ```

// The platform name that marks Windows mappings.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:25], [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:30:36]
SDL_PLATFORM_WINDOWS :: "Windows";
// The platform name that marks macOS mappings.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:25]
SDL_PLATFORM_MACOS :: "Mac OS X";
// The platform name that marks Linux mappings.
SDL_PLATFORM_LINUX :: "Linux";
// The bit of a hat value that means up.
SDL_HAT_UP_BIT :: 0x01;
// The bit of a hat value that means right.
SDL_HAT_RIGHT_BIT :: 0x02;
// The bit of a hat value that means down.
SDL_HAT_DOWN_BIT :: 0x04;
// The bit of a hat value that means left.
SDL_HAT_LEFT_BIT :: 0x08;

// Whether a mapped input is a button, an axis or a hat (d-pad) direction.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:25], [@jblow-stream-2025-03-26-you-are-educated-stupid-cannot-understand, 0:11:39], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:29:52]
SDL_Input_Type :: enum {
    UNINITIALIZED :: 0;
    BUTTON :: 1;
    AXIS :: 2;
    HAT :: 3;
}

// The part of a standard controller an input is mapped onto.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:25], [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:30:40], [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him, 0:29:46]
SDL_Input_Target :: enum {
    UNINITIALIZED :: 0;
    LEFTX :: 1;
    RIGHTX :: 2;
    LEFTY :: 3;
    RIGHTY :: 4;
    LEFT_TRIGGER :: 5;
    RIGHT_TRIGGER :: 6;
    DPAD_LEFT :: 7;
    DPAD_RIGHT :: 8;
    DPAD_UP :: 9;
    DPAD_DOWN :: 10;
    BACK :: 11;
    GUIDE :: 12;
    START :: 13;
    LEFT_SHOULDER :: 14;
    RIGHT_SHOULDER :: 15;
    LEFT_STICK :: 16;
    RIGHT_STICK :: 17;
    A :: 18;
    B :: 19;
    X :: 20;
    Y :: 21;
}

// One mapping entry: the physical input (`type`, `index`, and `subindex` for a hat) that drives `target`.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:25]
SDL_Input_Map :: struct {
    target: SDL_Input_Target;
    type: SDL_Input_Type;
    index: s32 = -1;
    subindex: s32 = -1;
}

// A controller's mapping: its `guid`, `name`, `platform` and the list of entries.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 2:31:25], [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:30:47]
SDL_Gamepad_Mapping :: struct {
    guid: string;
    name: string;
    platform: string;
    mappings: [..] SDL_Input_Map;
}

#load "../mapping.jai";
#load "database.jai";

#scope_module
#import "Basic";
