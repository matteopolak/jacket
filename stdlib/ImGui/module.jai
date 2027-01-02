// Bindings to Dear ImGui, an immediate-mode UI library with a C++ interface.
//
// Create a context with `CreateContext`, call `NewFrame` each frame, build windows between `Begin` and
// `End`, then call `Render` and draw the result of `GetDrawData`.
//
// `Text` and the other printf-style functions take a Jai format string and its arguments. A function that takes a text
// as two pointers also takes a `string`.

// The declarations are the recipe's; `jacket dep add imgui@<version>` changes their version.
using Declarations :: #import "Extensions/Bindings/ImGui";

#load "formatted.jai";
