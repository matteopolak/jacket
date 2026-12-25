// test: skip_on(.ANDROID, .IOS, .WASM, reason = "needs the native SDL library, which has no binding for Android, iOS or wasm") skip_on(.WINDOWS, cpu = .ARM64)
// The flags and enums of SDL2 are types whose members read under the short names (`.RESIZABLE`) and the C names
// (`SDL_WINDOW_RESIZABLE`), and every C name is also an untyped constant, so code written for C compiles: flags or'd
// together, `0` and a variable of the flags type all pass as the `flags` of SDL_CreateWindow and SDL_Init. The calls
// that need a display sit in a procedure that never runs. The constants of a flag set have its type, so a variable made of
// them passes as it is, and an integer of the flags' type combines with them as in C.
#import "Basic";
#import "SDL";

window_forms :: () {
    flags: SDL_WindowFlags = SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE;
    flags |= SDL_WINDOW_ALWAYS_ON_TOP;
    typed := SDL_WindowFlags.SDL_WINDOW_RESIZABLE;
    desktop: u32 = xx SDL_WindowFlags.SDL_WINDOW_FULLSCREEN_DESKTOP;

    inferred := SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE | SDL_WINDOW_ALLOW_HIGHDPI | SDL_WINDOW_HIDDEN;
    _ := SDL_CreateWindow("inferred", 0, 0, 1, 1, inferred);
    drawing := SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC;
    _ := SDL_CreateRenderer(null, -1, drawing);

    a := SDL_CreateWindow("a", 0, 0, 1, 1, 0);
    b := SDL_CreateWindow("b", 0, 0, 1, 1, SDL_WINDOW_OPENGL | SDL_WINDOW_SHOWN);
    c := SDL_CreateWindow("c", 0, 0, 1, 1, flags);
    _ := SDL_CreateWindow("d", 0, 0, 1, 1, SDL_WINDOW_OPENGL | flags);
    _ := SDL_CreateWindow("e", 0, 0, 1, 1, typed);
    _ := SDL_CreateWindow("f", 0, 0, 1, 1, .RESIZABLE | .ALLOW_HIGHDPI);
    _ := SDL_CreateWindow("g", 0, 0, 1, 1, .SDL_WINDOW_VULKAN);

    if SDL_GetWindowFlags(a) & SDL_WINDOW_MOUSE_FOCUS {}
    if SDL_GetWindowFlags(a) & SDL_WindowFlags.MOUSE_FOCUS {}
    if desktop & SDL_WINDOW_FULLSCREEN {}

    renderer := SDL_CreateRenderer(a, -1, .ACCELERATED | .PRESENTVSYNC);
    renderer = SDL_CreateRenderer(b, -1, SDL_RendererFlags.ACCELERATED);
    renderer = SDL_CreateRenderer(c, -1, SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC);

    axis := SDL_GameControllerGetAxis(null, SDL_GameControllerAxis.SDL_CONTROLLER_AXIS_LEFTX);
    axis = SDL_GameControllerGetAxis(null, .LEFTX);
    axis = SDL_GameControllerGetAxis(null, SDL_CONTROLLER_AXIS_RIGHTY);

    event: SDL_Event;
    if event.type == SDL_QUIT {}
    if event.type == .SDL_QUIT {}
    if event.type == .QUIT {}
    if event.key.type == SDL_KEYDOWN {}

    if event.type == {
        case SDL_QUIT; return;
        case .SDL_KEYDOWN; return;
    }

    if event.key.keysym.sym == SDLK_ESCAPE {}
    if event.key.keysym.sym == .SDLK_ESCAPE {}

    name := SDL_GetKeyName(event.key.keysym.sym);
    name = SDL_GetKeyName(SDLK_a);
    name = SDL_GetKeyName(.SDLK_a);
    _: SDL_Keycode = .SDLK_UP;

    if event.key.keysym.sym == {
        case SDLK_a; return;
        case .SDLK_b; return;
    }

    if event.key.keysym.scancode == SDL_SCANCODE_ESCAPE {}
    if event.key.keysym.scancode == .ESCAPE {}

    SDL_Init(SDL_INIT_VIDEO | SDL_INIT_AUDIO);
    SDL_Init(SDL_INIT_VIDEO);
    SDL_Init(.SDL_INIT_VIDEO);
    SDL_Init(.VIDEO | .EVENTS);
    SDL_InitSubSystem(SDL_InitFlags.SDL_INIT_GAMECONTROLLER);
}

main :: () {
    // The members, the C names and the constants all have one value.
    assert(cast(u32) SDL_WindowFlags.RESIZABLE == 32);
    assert(cast(u32) SDL_WindowFlags.SDL_WINDOW_RESIZABLE == SDL_WINDOW_RESIZABLE);
    assert(SDL_WINDOW_RESIZABLE == 32 && SDL_WINDOW_OPENGL == 2);

    #assert type_of(SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE) == SDL_WindowFlags;
    #assert type_of(SDL_RENDERER_ACCELERATED | SDL_RENDERER_PRESENTVSYNC) == SDL_RendererFlags;

    // An integer of the flags' type takes them as in C.
    integer: u32 = 34;

    assert(integer & SDL_WINDOW_RESIZABLE != 0 && integer & SDL_WINDOW_FULLSCREEN == 0);
    assert((integer | SDL_WINDOW_OPENGL) == 34);
    assert(cast(u32) (SDL_WindowFlags.OPENGL | SDL_WindowFlags.RESIZABLE) == (SDL_WINDOW_OPENGL | SDL_WINDOW_RESIZABLE));
    assert(cast(u32) SDL_InitFlags.VIDEO == SDL_INIT_VIDEO && SDL_INIT_VIDEO == 0x20);
    assert(cast(u32) SDL_InitFlags.SDL_INIT_AUDIO == SDL_INIT_AUDIO && SDL_INIT_AUDIO == 0x10);
    assert(cast(u32) SDL_RendererFlags.ACCELERATED == SDL_RENDERER_ACCELERATED);
    assert(cast(s32) SDL_GameControllerAxis.LEFTX == SDL_CONTROLLER_AXIS_LEFTX);
    assert(cast(u32) SDL_Scancode.ESCAPE == SDL_SCANCODE_ESCAPE);
    assert(cast(u32) SDL_EventType.QUIT == SDL_QUIT && SDL_QUIT == 0x100);
    assert(cast(u32) SDL_KeyCode.ESCAPE == SDLK_ESCAPE);

    if cast(s32) SDL_WindowFlags.RESIZABLE < 0 window_forms();

    // The timer subsystem needs no display.
    assert(SDL_InitSubSystem(SDL_INIT_TIMER) == 0);
    assert(SDL_WasInit(SDL_INIT_TIMER) == SDL_INIT_TIMER);
    assert(SDL_WasInit(.TIMER) == SDL_INIT_TIMER);
    SDL_QuitSubSystem(.SDL_INIT_TIMER);
    assert(SDL_WasInit(SDL_INIT_TIMER) == 0);
}

// Ours: SDL binding generated from the headers, checked against the installed library
//= exit 0
