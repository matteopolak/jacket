// Keyboard, mouse, touch and window events for windows made with `Window_Creation`.
//
// Call `update_window_events` once per frame, then read `events_this_frame` for what happened and
// `input_button_states` for what is held. Each state is a `Key_Current_State` bit set indexed by
// `Key_Code`.
//
// ```jai,no_run
// #import "Window_Creation";
// #import "Input";
//
// window := create_window(800, 600, "input");
// while true {
//     update_window_events();
//     for events_this_frame {
//         if it.type == .QUIT return;
//         if it.type == .KEYBOARD && it.key_code == .ESCAPE return;
//     }
//     if input_button_states[Key_Code.MOUSE_BUTTON_LEFT] & .START print("click at %, %\n", mouse_delta_x, mouse_delta_y);
// }
// ```

// test: skip_on(.WASM, .ANDROID, .IOS, reason = "needs a native window, which Window_Creation makes on no wasm, Android or iOS target")

#load "types.jai";

// The wheel delta of one notch of a mouse wheel.
// Sources: [@52gearsent-svg/focus, modules/Linux_Display/ldx_input.jai:359], [@buzzwordchief/focus, modules/Linux_Display/ldx_input.jai:359], [@corruptmemory/jai-fun, modules/Linux_Display/ldx_input.jai:375]
WHEEL_DELTA :: 120;

#if OS == .LINUX {
    #load "x11-keys.jai";
    #load "x11-events.jai";
}

#if OS == .WINDOWS {
    #load "windows-keys.jai";
    #load "windows-events.jai";
}

#if OS == .WASM {
    #load "wasm-events.jai";
}

// The events collected since the last `update_window_events`.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:572], [@irvingwash/pcompa, main.jai:224], [@arjenwitteveen/jai-midi, examples/keys.jai:98]
events_this_frame: [..] Event;
// Whether the application has input focus.
// Sources: [@jblow-stream-2025-11-27-fast-travel, 0:05:41], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:22:29], [@jblow-stream-2021-11-21-changing-laws-universe, 2:21:57]
input_application_has_focus := false;
// The current state of each key and button, indexed by `Key_Code`.
// Sources: [@qiekn/enigmash, src/editor/editor.jai:427], [@carterhall/ender, main.jai:100]
input_button_states: [NUM_BUTTON_STATES] Key_Current_State;
// How far the mouse moved horizontally since the last `update_window_events`.
// Sources: [@irvingwash/pcompa, main.jai:288], [@carterhall/ender, main.jai:215]
mouse_delta_x: int;
// How far the mouse moved vertically since the last `update_window_events`.
// Sources: [@irvingwash/pcompa, main.jai:289], [@carterhall/ender, main.jai:216]
mouse_delta_y: int;
// How far the mouse wheel turned since the last `update_window_events`.
// Sources: [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 1:42:36], [@jblow-stream-2021-08-26-juicing-2, 1:33:57], [@jblow-stream-chaos-can-we-kill-him, 0:48:53]
mouse_delta_z: int;

// How far the mouse wheel turned along each axis, in the units of `Event.wheel_delta`.
// Sources: [@focus-editor/focus, src/main.jai:591], [@corruptmemory/jai-fun, modules/Linux_Display/linux_display.jai:365]
Wheel_Delta :: struct {
    vertical: s32;
    horizontal: s32;
}

// The wheel turns since the last `update_window_events`, by axis. Positive vertical is up.
// Sources: [@focus-editor/focus, src/main.jai:591], [@corruptmemory/jai-fun, modules/Linux_Display/linux_display.jai:260]
mouse_wheel_delta: Wheel_Delta;

#if OS == .MACOS {
    // Whether the window is minimized.
    // Sources: [@focus-editor/focus, src/draw.jai:15], [@qiekn/mewlife, modules/imgui_sgpu/input.jai:51], [@goldhorizon/focal, src/draw.jai:15]
    window_minimized := false;
    // Events that the program or a library made up, to be handed out with the real ones.
    // Sources: [@kevinw/jaitro, src/macosx.jai:471], [@kevinw/jai-shooter, src/macosx.jai:471]
    osx_externally_generated_events: [..] Event;

    #load "cocoa-events.jai";
}

#if OS == .WINDOWS {
    Gamepad_Lib :: #import "Gamepad";

    // Whether the window is minimized.
    // Sources: [@focus-editor/focus, src/draw.jai:15], [@qiekn/mewlife, modules/imgui_sgpu/input.jai:51], [@goldhorizon/focal, src/draw.jai:15]
    window_minimized := false;
}

// The windows resized since the last `update_window_events`.
//
// ```jai
// for get_window_resizes() print("% x %\n", it.width, it.height);
// assert(get_window_resizes().count == 0);
// ```
// Sources: [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 1:21:36], [@konnortimmons1297/code_searcher, code_search.jai:560], [@irvingwash/pcompa, main.jai:212]
get_window_resizes :: () -> [] Window_Resize_Record {
    return resize_records;
}

// The windows moved since the last `update_window_events`.
//
// ```jai
// assert(get_window_moves().count == 0);
// ```
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:30:03], [@karl-zylinski-2025-08-04-watch-odin-programmer-try-jai-live, 1:34:15], [@jblow-stream-2021-08-04-harvey-dent-can-we-trust-him, 2:09:20]
get_window_moves :: () -> [] Window_Move_Record {
    return move_records;
}

// Records a resize for `get_window_resizes`. The window backends call it; programs rarely need to.
// Sources: [@52gearsent-svg/focus, modules/Linux_Display/ldx_input.jai:457], [@corruptmemory/jai-fun, modules/Linux_Display/ldx_input.jai:473], [@kevinw/jai-shooter, src/macosx.jai:490]
add_resize_record :: (hwnd: Window_Type, width: s32, height: s32) {
    add_to_frame(*resize_records, Window_Resize_Record.{ hwnd, width, height });
}

// Starts a new frame: drops this frame's events and resize or move records, zeroes the mouse deltas
// and clears the `START` and `END` flags while keeping `DOWN`. `update_window_events` calls it first.
//
// ```jai
// input_button_states[Key_Code.SPACEBAR] = .DOWN | .START;
// input_per_frame_event_and_flag_update();
// assert(input_button_states[Key_Code.SPACEBAR] == .DOWN);
// ```
// Sources: [@corruptmemory/jai-wayland, tests/input_test.jai:52], [@grouflon/yae-jai, platform/platform_wasm.jai:31], [@katajisto/trueno, src/main.jai:194]
input_per_frame_event_and_flag_update :: () {
    // A new frame retains held buttons and discards transition flags.
    for *state: input_button_states state.* &= .DOWN;
    for *event: events_this_frame Basic.array_free(event.files);

    Basic.array_reset_keeping_memory(*events_this_frame);
    Basic.array_reset_keeping_memory(*resize_records);
    Basic.array_reset_keeping_memory(*move_records);
    mouse_delta_x = 0;
    mouse_delta_y = 0;
    mouse_delta_z = 0;
    mouse_wheel_delta = .{};
}

#scope_module
Window_Type :: WT.Window_Type;

WT :: #import "Window_Type";
Basic :: #import "Basic";

// Whether losing the keyboard focus releases `code`: a gamepad's buttons are read whatever has the focus.
follows_focus :: (code: Key_Code) -> bool {
    return code < .GAMEPAD_0_BEGIN || code > .GAMEPAD_3_END;
}

resize_records: [..] Window_Resize_Record;
move_records: [..] Window_Move_Record;

// The per-frame arrays outlive the frame's temporary storage, so they always grow with the
// default allocator, never the caller's context allocator (a program may set it to temp).
add_to_frame :: (array: *[..] $T, item: T) {
    if !array.allocator.proc array.allocator = context.default_allocator;
    Basic.array_add(array, item);
}
