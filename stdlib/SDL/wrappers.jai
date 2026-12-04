#scope_file
#if OS == .LINUX {
    #import "X11";
}
#scope_export

// The window system's message, which SDL hands out only by pointer.
SDL_SysWMmsg :: struct {}

// The window handles of a window, for the windowing system the program runs on.
// Sources: [@jblow-stream-2019-01-29-compiler-bug-fixin-yo6vytkxboe, 1:44:55]
SDL_SysWMinfo :: struct {
    version: SDL_version;
    subsystem: SDL_SYSWM_TYPE;
    info: union {
        #if OS == .WINDOWS {
            win: struct {
                window: *void;
            };
        } else #if OS == .LINUX {
            x11: struct {
                display: *Display;
                window: Window;
            };
        } else #if OS == .MACOS {
            cocoa: struct {
                window: *void;
            };
        }
    };
}

// The public WM record is a platform prefix, while current SDL2
// reserves a 64-byte native union. Never let SDL write into the public prefix.
SDL_GetWindowWMInfo :: (window: *SDL_Window, info: *SDL_SysWMinfo) -> SDL_bool #c_call {
    if !info {
        NativeSDL.set_error("SDL_GetWindowWMInfo requires an output record");
        return SDL_FALSE;
    }

    native: NativeSDL.WM_Info;
    native.version.major = info.version.major;
    native.version.minor = info.version.minor;
    native.version.patch = info.version.patch;
    result := cast(SDL_bool) NativeSDL.get_wm_info(window, *native);
    if result == SDL_FALSE return result;

    #if OS == .WINDOWS expected :: SDL_SYSWM_WINDOWS;
    else #if OS == .LINUX expected :: SDL_SYSWM_X11;
    else expected :: SDL_SYSWM_COCOA;

    if native.subsystem != cast(s32) expected {
        NativeSDL.set_error("SDL window subsystem cannot be represented by the public SDL_SysWMinfo");
        return SDL_FALSE;
    }

    info.version.major = native.version.major;
    info.version.minor = native.version.minor;
    info.version.patch = native.version.patch;
    info.subsystem = cast(SDL_SYSWM_TYPE) native.subsystem;

    #if OS == .WINDOWS {
        info.info.win.window = native.info.pointers[0];
    } else #if OS == .LINUX {
        info.info.x11.display = cast(*Display) native.info.pointers[0];
        info.info.x11.window = cast(Window) native.info.pointers[1];
    } else {
        info.info.cocoa.window = native.info.pointers[0];
    }

    return result;
}

// SDK-owned native pointer remains unchanged. Public int is 64-bit, while C
// int is 32-bit; normalize the specified nonzero close flag before the C call.
SDL_LoadBMP_RW :: (src: *SDL_RWops, freesrc: int) -> *SDL_Surface #c_call {
    return cast(*SDL_Surface) NativeSDL.load_bmp_rw(cast(*NativeSDL.RWops) src,
                                                  cast(s32) ifx freesrc == 0 then 0 else 1);
}

// The function-like macros of the SDL headers, which have no symbol in the library.

// Loads the BMP file at `file`: `SDL_LoadBMP_RW` on `SDL_RWFromFile(file, "rb")`, closing the stream.
// Sources: [@mimhufford/jaidoku, jaidoku.jai:157]
SDL_LoadBMP :: (file: *u8) -> *SDL_Surface {
    return SDL_LoadBMP_RW(SDL_RWFromFile(file, "rb"), 1);
}

// Saves `surface` as the BMP file at `file`, closing the stream.
SDL_SaveBMP :: (surface: *SDL_Surface, file: *u8) -> s32 {
    return SDL_SaveBMP_RW(surface, SDL_RWFromFile(file, "wb"), 1);
}

// Loads the WAV file at `file`, closing the stream.
SDL_LoadWAV :: (file: *u8, spec: *SDL_AudioSpec, audio_buf: **u8, audio_len: *u32) -> *SDL_AudioSpec {
    return SDL_LoadWAV_RW(SDL_RWFromFile(file, "rb"), 1, spec, audio_buf, audio_len);
}

// Fills `version` with the version of the headers the bindings were made from.
SDL_VERSION :: (version: *SDL_version) {
    version.major = SDL_MAJOR_VERSION;
    version.minor = SDL_MINOR_VERSION;
    version.patch = SDL_PATCHLEVEL;
}

// Whether the headers' version is at least `major.minor.patch`.
SDL_VERSION_ATLEAST :: (major: s32, minor: s32, patch: s32) -> bool {
    return SDL_MAJOR_VERSION > major
        || (SDL_MAJOR_VERSION == major && (SDL_MINOR_VERSION > minor || (SDL_MINOR_VERSION == minor && SDL_PATCHLEVEL >= patch)));
}

// The mask of mouse button `x`, counting from 1.
SDL_BUTTON :: (x: s32) -> u32 {
    return cast(u32) (1 << (x - 1));
}

// A window position that leaves `display` undefined or centers on it.
SDL_WINDOWPOS_UNDEFINED_DISPLAY :: (display: s32) -> s32 {
    return cast(s32) (SDL_WINDOWPOS_UNDEFINED_MASK | display);
}

// Returns the window position that centers a window on the display with index `display`.
SDL_WINDOWPOS_CENTERED_DISPLAY :: (display: s32) -> s32 {
    return cast(s32) (SDL_WINDOWPOS_CENTERED_MASK | display);
}

#scope_file
NativeSDL :: #import "internal/bindings/sdl-native";
#if OS == .LINUX #import "X11";
