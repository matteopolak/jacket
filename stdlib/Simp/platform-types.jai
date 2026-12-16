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
    // What the window's platform draws with, set when the window is first drawn into.
    specific: Window_Info_Platform_Specific;
}

// The part of a `Window_Info` that belongs to the platform. On Linux it is the GLX window that is drawn into, which is
// the X window itself; on Windows it is the window's device context; elsewhere it is empty.
// Sources: [@qiekn/jai-software-rasterizer, 666_playground/modules/Checkno/backend/gl.jai:17], [@pixelrifts/jai-shader-transpiler, src/backend.jai:69]
Window_Info_Platform_Specific :: struct {
    #if OS == .LINUX {
        glx_window: X.GLXWindow;
    } else #if OS == .WINDOWS {
        hdc: Win.HDC;
    }
}

// Where the origin is: `RIGHT_HANDED` is the bottom left with y growing up, `LEFT_HANDED` the top left with y
// growing down.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:541], [@jdiaz97/bombjai, src/core/main.jai:14], [@mohankumargupta/shortcuts, shortcuts.jai:70]
Simp_Coordinate_System :: enum u32 {
    RIGHT_HANDED;
    LEFT_HANDED;
}

// The part of a `Pending_Readback` that belongs to the graphics API: the two framebuffers and the pixel buffer.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 0:11:24]
Pixel_Read_Platform :: struct {
    #if render_api == .OPENGL {
        src_fbo_handle: u32;
        dest_fbo_handle: u32;
        pbo: u32;
    }
}
