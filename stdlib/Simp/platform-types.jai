// What Simp keeps for each window it draws into.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 1:35:46], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 0:39:19], [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:16:39]
Window_Info :: struct {
    window: Window_Type;
    window_width: s32;
    window_height: s32;
    // Device pixels per drawing unit.
    pixel_scale: float = 1;
    // The multisample count the window got, and the count asked for.
    msaa: s32;
    wanted_msaa: s32;
    backend_initted_for_this_window: bool;
}

// Where the origin is: `RIGHT_HANDED` is the bottom left with y growing up, `LEFT_HANDED` the top left with y
// growing down.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:541], [@jdiaz97/bombjai, src/core/main.jai:14], [@mohankumargupta/shortcuts, shortcuts.jai:70]
Simp_Coordinate_System :: enum u32 {
    RIGHT_HANDED;
    LEFT_HANDED;
}

#scope_module
// A pending copy of a render target's pixels to the CPU, started by `pixel_read_begin`.
Pixel_Read :: struct {
    dest_format: Texture_Format;
    dest_srgb: bool;
    dest_width: s32;
    dest_height: s32;
    // Size of the result in bytes.
    dest_size: s64;
    // Reverse the row order.
    flip: bool;
    // The render target the read is blitted into, then read from.
    intermediate_texture: Texture;
    using platform: Pixel_Read_Platform;
}
#scope_export

// The part of a [Pixel_Read] that belongs to the graphics API: the two framebuffers and the pixel buffer.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24]
Pixel_Read_Platform :: struct {
    #if render_api == .OPENGL {
        src_fbo_handle: u32;
        dest_fbo_handle: u32;
        pbo: u32;
    }
}
