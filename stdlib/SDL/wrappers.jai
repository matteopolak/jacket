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

// The function-like macros of the SDL headers, which have no symbol in the library.

// Loads the BMP file at `file`: `SDL_LoadBMP_RW` on `SDL_RWFromFile(file, "rb")`, closing the stream.
// Sources: [@mimhufford/jaidoku, jaidoku.jai:157]
SDL_LoadBMP :: (file: *u8) -> *SDL_Surface {
    return SDL_LoadBMP_RW(SDL_RWFromFile(file, "rb"), 1);
}

// Fills `version` with the version of the headers the bindings were made from.
SDL_VERSION :: (version: *SDL_version) {
    version.major = SDL_MAJOR_VERSION;
    version.minor = SDL_MINOR_VERSION;
    version.patch = SDL_PATCHLEVEL;
}

// The mask of mouse button `x`, counting from 1.
SDL_BUTTON :: (x: s32) -> u32 {
    return cast(u32) (1 << (x - 1));
}

#scope_file
NativeSDL :: #import "internal/bindings/sdl-native";
#if OS == .LINUX #import "X11";
