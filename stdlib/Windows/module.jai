// Bindings to the Win32 API: kernel32, user32, gdi32 and other system libraries, with their types and
// constants.
//
// A C enum is a Jai enum whose values are also constants under their C names, and `BOOL` is an enum with `FALSE` and
// `TRUE`, so `GetStdHandle(.STD_OUTPUT_HANDLE)` works. A pointer parameter that Windows marks optional defaults to `null`.

#assert OS == .WINDOWS, "Windows requires its documented native platform";

// `internal/bindings/windows-api` loads the declarations; the library's own code imports it too,
// so a project that ships its own `Windows` module never reaches the library internals.
using Declarations :: #import "internal/bindings/windows-api";
