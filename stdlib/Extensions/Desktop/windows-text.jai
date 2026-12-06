#scope_module
// IMM32 positioning and decoding belong to this extension.
set_rect :: (window: W.HWND, enabled: bool, x: float, y: float, height: float) {
    imc := W.ImmGetContext(window);
    if !imc return;

    defer W.ImmReleaseContext(window, imc);

    if !enabled {
        W.ImmNotifyIME(imc, .NI_COMPOSITIONSTR, .CPS_CANCEL, 0);
        return;
    }

    form: W.COMPOSITIONFORM;
    form.dwStyle = W.CFS_POINT; // In client coordinates.
    form.ptCurrentPos = .{ cast(s32) x, cast(s32) (y + height) };
    W.ImmSetCompositionWindow(imc, *form);
}

read_text :: (window: W.HWND, index: u32) -> string {
    imc := W.ImmGetContext(window);
    if !imc return "";

    defer W.ImmReleaseContext(window, imc);
    bytes := W.ImmGetCompositionStringW(imc, index, null, 0);
    if bytes <= 0 || bytes % 2 != 0 return "";

    Basic.push_allocator(context.default_allocator);
    units := Basic.NewArray(bytes / 2, u16);

    defer Basic.array_free(units);
    if W.ImmGetCompositionStringW(imc, index, units.data, cast(u32) bytes) != bytes return "";

    text, ok := Utf8.wide_to_utf8(units.data, cast(s32) units.count);
    if !ok return "";

    return text;
}

is_enabled :: (window: W.HWND) -> bool {
    for hook: window_hooks if hook.window == window return hook.enabled;
    return false;
}

// Convert IMM32's UTF-16 cursor to the UTF-8 byte offset carried by Input events.
cursor_offset :: (window: W.HWND, text: string) -> int {
    imc := W.ImmGetContext(window);
    if !imc return text.count;

    defer W.ImmReleaseContext(window, imc);
    cursor := W.ImmGetCompositionStringW(imc, W.GCS_CURSORPOS, null, 0); // Returns the position directly.
    if cursor <= 0 return 0;

    Basic.push_allocator(context.default_allocator);
    wide, ok, bytes := Utf8.utf8_to_wide(text);
    if !ok return text.count;

    defer Basic.free(wide);
    units := Basic.min(cursor, bytes / 2);
    if units > 0 && units < bytes / 2 && wide[units - 1] >= 0xd800 && wide[units - 1] <= 0xdbff units -= 1;
    if units == 0 return 0;

    prefix, converted := Utf8.wide_to_utf8(wide, units);
    if !converted return text.count;

    defer Basic.free(prefix);

    return prefix.count;
}

#scope_module
Utf8 :: #import "Windows_Utf8";
