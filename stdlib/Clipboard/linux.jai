// Returns a copy of the clipboard's text, allocated with `context.allocator`, or an empty string
// when it holds none. `win` is the X11 window that asks, or 0 for none.
// Sources: [@grouflon/yae-jai, platform/platform_windows.jai:65], [@breush/lava-jai, modules/Crater/dwm.jai:101], [@gmoshkin/dotfiles, jai/clipboard.jai:48]
os_clipboard_get_text :: (win: Window) -> string {
    bytes: *u8;
    count: Size;
    result := native_read(win, *bytes, *count);

    defer if bytes native_free(bytes);
    if result != 0 return unreadable("X11 clipboard text retrieval failed");
    if cast(u64) count > 0x7fffffffffffffff return unreadable("X11 clipboard text exceeds string storage limits");

    return copy_string(.{ cast(int) count, bytes });
}

// Returns a copy of the clipboard's text, allocated with `context.allocator`, or an empty string
// when it holds none.
// Sources: [@grouflon/yae-jai, platform/platform_windows.jai:65], [@breush/lava-jai, modules/Crater/dwm.jai:101], [@gmoshkin/dotfiles, jai/clipboard.jai:48]
os_clipboard_get_text :: () -> string {
    return os_clipboard_get_text(cast(Window) 0);
}

// Replaces the clipboard's contents with `text`.
// Sources: [@grouflon/yae-jai, platform/platform_windows.jai:70], [@davidcolson/photon, source/main.jai:1390], [@gmoshkin/dotfiles, jai/clipboard.jai:43]
os_clipboard_set_text :: (win: Window, text: string) {
    result := native_text(win, text.data, cast(Size) text.count);
    clipboard_check(result == 0, "X11 clipboard text write failed");
}

// Replaces the clipboard's contents with `text`.
// Sources: [@grouflon/yae-jai, platform/platform_windows.jai:70], [@davidcolson/photon, source/main.jai:1390], [@gmoshkin/dotfiles, jai/clipboard.jai:43]
os_clipboard_set_text :: (text: string) {
    os_clipboard_set_text(cast(Window) 0, text);
}

// Replaces the clipboard's contents with an image of `width` by `height` pixels, `channels` bytes
// each (3 for RGB, 4 for RGBA), rows top first; `flip` takes the rows bottom first.
// Sources: [@kevinw/jai-shooter, src/main.jai:1140]
os_clipboard_set_bitmap :: (win: Window, width: s32, height: s32, pixels: *u8, channels: s32, flip := false) {
    result := native_bitmap(win, width, height, pixels, channels, cast(s32) flip);
    clipboard_check(result == 0, "X11 clipboard bitmap write failed");
}

// Replaces the clipboard's contents with an image of `width` by `height` pixels, `channels` bytes
// each (3 for RGB, 4 for RGBA), rows top first; `flip` takes the rows bottom first.
// Sources: [@kevinw/jai-shooter, src/main.jai:1140]
os_clipboard_set_bitmap :: (width: s32, height: s32, pixels: *u8, channels: s32, flip := false) {
    os_clipboard_set_bitmap(cast(Window) 0, width, height, pixels, channels, flip);
}

#scope_module
// Window is the canonical public X11 XID type, never a replacement record.
#import "X11";

Threads :: #import "internal/bindings/posix/threads";

clipboard_check :: (success: bool, message: string) -> bool {
    if success return true;
    context.logger(message, context.logger_data, Log_Info.{ common_flags = .ERROR });
    assert(false, message);
    return false;
}

Clipboard_X11 :: #import "internal/bindings/clipboard-x11";

#if size_of(*void) == 4 {
    Size :: u32; // C's `size_t`.
} else {
    Size :: u64;
}

native_read :: (parent: Window, text: **u8, size: *Size) -> s32 {
    links_native_dependencies();
    return Clipboard_X11.portable_clipboard_read(parent, text, size);
}

native_text :: (parent: Window, text: *u8, size: Size) -> s32 {
    links_native_dependencies();
    return Clipboard_X11.portable_clipboard_text(parent, text, size);
}

native_bitmap :: (parent: Window, width: s32, height: s32, pixels: *u8, channels: s32, flip: s32) -> s32 {
    links_native_dependencies();
    return Clipboard_X11.portable_clipboard_bitmap(parent, width, height, pixels, channels, flip);
}

native_free :: Clipboard_X11.portable_clipboard_free;

// Links libX11 and libpthread, which the C code behind these procedures calls. The compiler links
// a library when code that runs names one of its procedures, and it can't see into the C code.
links_native_dependencies :: () {
    x11 := XOpenDisplay;
    threads := Threads.pthread_create;
    assert(x11 != null && threads != null);
}
