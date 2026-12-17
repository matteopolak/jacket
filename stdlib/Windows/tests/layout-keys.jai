// test: only(.WINDOWS) serial
// Serial: a window another test opens takes the focus, and the focus loss releases the held key
// with a KEYBOARD event in the frame this test reads.
#import "Basic";
W :: #import "Windows";
WC :: #import "Window_Creation";
I :: #import "Input";

main :: () {
    window := WC.create_window(200, 100, "Native keyboard layout input");

    assert(window != null);
    defer assert(W.DestroyWindow(window) != 0);
    I.update_window_events();
    mapped_count: int;

    for vk: u32.[W.VK_OEM_1, W.VK_OEM_2, W.VK_OEM_PLUS, W.VK_OEM_COMMA, W.VK_OEM_MINUS, W.VK_OEM_PERIOD, W.VK_ADD, W.VK_SUBTRACT, W.VK_MULTIPLY, W.VK_DIVIDE] {
        // Compare the production event path with the active native keyboard layout,
        // without loading/activating another layout or changing user preferences.
        expected := W.MapVirtualKeyW(vk, 2) & 0xffff;
        if expected >= #char "a" && expected <= #char "z" expected -= 32;
        if expected < 32 || expected > 126 expected = 0;

        assert(cast(u32) I.get_key_code(vk) == expected);
        if expected == 0 continue;

        mapped_count += 1;
        inverse := W.VkKeyScanW(cast(u16) expected);
        if inverse == -1 assert(I.get_vk(cast(I.Key_Code) expected) == 0);
        else assert(I.get_vk(cast(I.Key_Code) expected) == cast(u64) (cast(s32) inverse & 0xff));

        assert(W.PostMessageW(window, W.WM_KEYDOWN, vk, 0) != 0);
        I.update_window_events();
        found := false;

        for event: I.events_this_frame if event.type == .KEYBOARD {
            assert(event.window == window && cast(u32) event.key_code == expected && event.key_pressed != 0);
            found = true;
        }

        assert(found);
        assert((I.input_button_states[expected] & .DOWN) != .NONE);
        assert(W.PostMessageW(window, W.WM_KEYUP, vk, 0) != 0);
        I.update_window_events();
        assert((I.input_button_states[expected] & .DOWN) == .NONE);
    }

    assert(mapped_count > 0);
    assert(I.get_key_code(0x12345678000000bf) == .UNKNOWN);
    assert(I.get_vk(.UNKNOWN) == 0);
    print("ok\n");
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0
