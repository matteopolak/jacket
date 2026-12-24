// Returns a copy of the clipboard's text, allocated with `context.allocator`, or an empty string
// when it holds none.
// Sources: [@grouflon/yae-jai, platform/platform_windows.jai:65], [@breush/lava-jai, modules/Crater/dwm.jai:101], [@gmoshkin/dotfiles, jai/clipboard.jai:48]
os_clipboard_get_text :: () -> string {
    open_clipboard();
    defer close_clipboard();
    if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 return alloc_string(0);

    handle := GetClipboardData(CF_UNICODETEXT);

    if handle == null return unreadable("native clipboard text retrieval failed");

    size := GlobalSize(handle);

    if size < 2 || size % 2 != 0 return unreadable("native clipboard text storage is invalid");

    wide := cast(*u16) GlobalLock(handle);

    if wide == null return unreadable("native clipboard text lock failed");

    defer unlock_memory(handle);
    count: int = 0;
    while cast(u64) count < size / 2 && wide[count] != 0 count += 1;

    if cast(u64) count >= size / 2 || count > 0x7fffffff return unreadable("native clipboard text is unterminated or oversized");
    if count == 0 return alloc_string(0);

    bytes := WideCharToMultiByte(CP_UTF8, 0x80, wide, cast(s32) count, null, 0, null, null);

    if bytes <= 0 return unreadable("native clipboard UTF-16 conversion failed");

    result := alloc_string(bytes);
    written := WideCharToMultiByte(CP_UTF8, 0x80, wide, cast(s32) count, result.data, bytes, null, null);

    if written != bytes {
        free(result);
        return unreadable("native clipboard UTF-8 conversion failed");
    }

    return result;
}

// Replaces the clipboard's contents with `text`.
// Sources: [@grouflon/yae-jai, platform/platform_windows.jai:70], [@davidcolson/photon, source/main.jai:1390], [@gmoshkin/dotfiles, jai/clipboard.jai:43]
os_clipboard_set_text :: (text: string) {
    assert(text.count <= 0x7fffffff);
    for byte: text assert(byte != 0, "Windows CF_UNICODETEXT cannot represent embedded NUL characters");

    count: s32 = 0;

    if text.count != 0 {
        count = MultiByteToWideChar(CP_UTF8, 8, text.data, cast(s32) text.count, null, 0);
        assert(count > 0, "clipboard text is not valid UTF-8");
    }

    handle := GlobalAlloc(GMEM_MOVEABLE, (cast(u64) count + 1) * 2);

    assert(handle != null, "native clipboard text allocation failed");
    transferred := false;

    defer if !transferred release_memory(handle);
    wide := cast(*u16) GlobalLock(handle);

    assert(wide != null, "native clipboard text lock failed");

    if count != 0 {
        written := MultiByteToWideChar(CP_UTF8, 8, text.data, cast(s32) text.count, wide, count);
        assert(written == count, "native clipboard text conversion failed");
    }

    wide[count] = 0;
    unlock_memory(handle);
    open_clipboard();
    defer close_clipboard();
    emptied := EmptyClipboard();

    assert(emptied != 0, "native clipboard clear failed");
    placed := SetClipboardData(CF_UNICODETEXT, handle);

    assert(placed != null, "native clipboard text write failed");
    transferred = true;
}

// Replaces the clipboard's contents with an image of `width` by `height` pixels, `channels` bytes
// each (3 for RGB, 4 for RGBA), rows top first; `flip` takes the rows bottom first.
// Sources: [@kevinw/jai-shooter, src/main.jai:1140]
os_clipboard_set_bitmap :: (width: s32, height: s32, pixels: *u8, channels: s32, flip := false) {
    assert(width > 0 && height > 0 && pixels != null);
    assert(channels == 3 || channels == 4, "clipboard bitmap accepts RGB or RGBA pixels");
    size := cast(u64) width * cast(u64) height * 4;

    assert(size <= 0xffffffff, "clipboard bitmap exceeds native DIB storage limits");
    handle := GlobalAlloc(GMEM_MOVEABLE, size_of(BITMAPV5HEADER) + size);

    assert(handle != null, "native clipboard bitmap allocation failed");
    transferred := false;

    defer if !transferred release_memory(handle);
    header := cast(*BITMAPV5HEADER) GlobalLock(handle);

    assert(header != null, "native clipboard bitmap lock failed");
    header.* = .{};
    header.bV5Size = cast(u32) size_of(BITMAPV5HEADER);
    header.bV5Width = width;
    header.bV5Height = -height;
    header.bV5Planes = 1;
    header.bV5BitCount = 32;
    header.bV5Compression = BI_BITFIELDS;
    header.bV5SizeImage = cast(u32) size;
    header.bV5RedMask = 0x00ff0000;
    header.bV5GreenMask = 0x0000ff00;
    header.bV5BlueMask = 0x000000ff;
    header.bV5AlphaMask = 0xff000000;
    header.bV5CSType = 0x73524742;
    header.bV5Intent = 4;
    dest := cast(*u8) (header + 1);

    for row: 0..height - 1 {
        source_row := row;
        if flip source_row = height - 1 - row;

        for column: 0..width - 1 {
            source := pixels + (cast(int) source_row * width + column) * channels;
            offset := (cast(int) row * width + column) * 4;
            dest[offset] = source[2];
            dest[offset + 1] = source[1];
            dest[offset + 2] = source[0];
            if channels == 4 dest[offset + 3] = source[3];
            else dest[offset + 3] = 255;
        }
    }

    unlock_memory(handle);
    open_clipboard();
    defer close_clipboard();
    emptied := EmptyClipboard();

    assert(emptied != 0, "native clipboard clear failed");
    placed := SetClipboardData(CF_DIBV5, handle);

    assert(placed != null, "native clipboard bitmap write failed");
    transferred = true;
}

#scope_module
#import "internal/bindings/windows-api/user";

owner: HWND;

open_clipboard :: () {
    if !owner {
        // A real, invisible native owner avoids OpenClipboard(NULL)'s ownership trap.
        owner = CreateWindowExA(0, "STATIC", "", 0, 0, 0, 0, 0, null, null, GetModuleHandleW(null), null);
        assert(owner != null, "native clipboard owner creation failed");
    }

    // Another process (a clipboard history, a remote-session sync) can hold the clipboard for a
    // moment; Windows documents retrying as the way to wait for it.
    opened := OpenClipboard(owner) != 0;

    for 1..100 {
        if opened break;

        Sleep(10);
        opened = OpenClipboard(owner) != 0;
    }

    assert(opened, "native clipboard is unavailable or busy");
}

close_clipboard :: () {
    closed := CloseClipboard();
    assert(closed != 0, "native clipboard close failed");
}

unlock_memory :: (handle: HGLOBAL) {
    SetLastError(0);
    result := GlobalUnlock(handle);
    assert(result != 0 || cast(u32) GetLastError() == 0, "native clipboard memory unlock failed");
}

release_memory :: (handle: HGLOBAL) {
    freed := GlobalFree(handle);
    assert(freed == null, "native clipboard memory release failed");
}
