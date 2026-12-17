// Bindings to Dear ImGui, an immediate-mode UI library with a C++ interface.
//
// Create a context with `CreateContext`, call `NewFrame` each frame, build windows between `Begin` and
// `End`, then call `Render` and draw the result of `GetDrawData`.

// One file for every system, with each difference between Windows, the Linux CPUs and the rest in an `#if` block.
#load "declarations.jai";

#load "formatted.jai";
