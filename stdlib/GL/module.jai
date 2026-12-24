// OpenGL bindings with a loader.
//
// Open a window with `Window_Creation`, call `gl_create_context` to make a context current, then call
// the functions directly, such as `glClear` or `glDrawArrays`; they live in the global `gl`. Constants
// (`GL_COLOR_BUFFER_BIT`) and the `GL*` types are module level.
//
// ```jai,no_run
// #import "Window_Creation";
// #import "GL";
//
// window := create_window(800, 600, "gl");
// gl_create_context(window, 3, 3);
// glClearColor(0.1, 0.1, 0.2, 1);
// glClear(GL_COLOR_BUFFER_BIT);
// ```

// test: skip_on(.WASM, .ANDROID, .IOS, reason = "GL has no binding for wasm, Android or iOS")

#module_parameters(
    // Logs GL errors.
    // Sources: [@grouflon/yae-jai, platform/platform_wasm.jai:311], [@franciscozacarias/imgui-jai-presentation, Source/Engine/Graphics_Backend.jai:4], [@kujukuju/kodajai, module.jai:9]
    DUMP_GL_ERRORS := false,
    // Loads every extension procedure.
    // Sources: [@stuart-mouse/lead-sheets, examples/imgui_sdl_gl_docking.jai:6], [@oh-facts/game_engine, code/main.jai:52], [@oh-facts/winter_game, modules/os/os_core.jai:9]
    ENABLE_ALL_EXTENSIONS := false,
    // The sample count of new contexts.
    // Sources: [@kujukuju/kodajai, module.jai:9], [@jakubmatyszczak/itor, src/main.jai:9]
    DEFAULT_MSAA: s32 = 4
)();

#assert OS == .WINDOWS || OS == .LINUX || OS == .MACOS, "GL requires its documented native platform";

#if ENABLE_ALL_EXTENSIONS {
    using Bindings :: #import "Extensions/Bindings/GL";
} else {
    using Bindings :: #import "Extensions/Bindings/GL/Core";
}

// The functions that are looked up, and which versions and extensions there are. `gl_create_context` fills it in, and so
// does `gl_load(*gl)` for a context made some other way.
// Sources: [@ivo-balbaert/the_way_to_jai, examples/33/33.5_gl_sdl.jai:29], [@4iwen/jai-glfw, examples/window.jai:29]
using gl: GL_Procedures;

#load "wrappers.jai";
