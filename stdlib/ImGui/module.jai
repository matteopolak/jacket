// Bindings to Dear ImGui, an immediate-mode UI library with a C++ interface.
//
// Create a context with `CreateContext`, call `NewFrame` each frame, build windows between `Begin` and
// `End`, then call `Render` and draw the result of `GetDrawData`.

#if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else {
    #load "declarations.jai";
}

#load "formatted.jai";
