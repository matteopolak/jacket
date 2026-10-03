// Bindings to the Win32 API: kernel32, user32, gdi32 and other system libraries, with their types and
// constants.

#assert OS == .WINDOWS, "Windows requires its documented native platform";

// `internal/bindings/windows-api` loads the declarations; the library's own code imports it too,
// so a project that ships its own `Windows` module never reaches the library internals.
using Declarations :: #import "internal/bindings/windows-api";
