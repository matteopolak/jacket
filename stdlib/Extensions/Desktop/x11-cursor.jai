#scope_module
// The cursor is the window's own X cursor, made from the standard cursor font.
apply_cursor :: (window: X11.Window, cursor: Mouse_Cursor) {
    display := Connection.get_display();

    if !display return;

    glyph: u32;

    if #complete cursor == {
        case .ARROW; glyph = 68; // XC_left_ptr
        case .TEXT; glyph = 152; // XC_xterm
        case .RESIZE_HORIZONTAL; glyph = 108; // XC_sb_h_double_arrow
        case .RESIZE_VERTICAL; glyph = 116; // XC_sb_v_double_arrow
        case .HAND; glyph = 60; // XC_hand2
    }

    shape := X11.XCreateFontCursor(display, glyph);

    X11.XDefineCursor(display, window, shape);
    X11.XFreeCursor(display, shape);
    X11.XFlush(display);
}
