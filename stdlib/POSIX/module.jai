// Bindings to the POSIX C library: file and directory operations, processes, threads, signals and dynamic
// loading, using each platform's own declarations.
//
// On Linux, [stat], [lstat] and [fstat] fill the same `stat_t` record on every architecture.

#assert OS == .LINUX || OS == .MACOS || OS == .ANDROID || OS == .IOS, "POSIX requires its documented native platform";

// Each part of the declarations (`internal/bindings/posix/<part>`, one for each group of headers) is imported here, so
// `#import "POSIX"` names everything the C headers declare. The library's own code imports just the parts it uses, so a
// project that ships its own `POSIX` module never reaches the library internals.
using Posix_Types :: #import "internal/bindings/posix/types";
using Posix_Platform :: #import "internal/bindings/posix/platform";
using Posix_Limits :: #import "internal/bindings/posix/limits";
using Posix_Errno :: #import "internal/bindings/posix/errno";
using Posix_Time :: #import "internal/bindings/posix/time";
using Posix_Memory :: #import "internal/bindings/posix/memory";
using Posix_Signals :: #import "internal/bindings/posix/signals";
using Posix_Threads :: #import "internal/bindings/posix/threads";
using Posix_Poll :: #import "internal/bindings/posix/poll";
using Posix_Process :: #import "internal/bindings/posix/process";
using Posix_Users :: #import "internal/bindings/posix/users";
using Posix_Terminal :: #import "internal/bindings/posix/terminal";
using Posix_Sockets :: #import "internal/bindings/posix/sockets";
using Posix_Dynamic_Loading :: #import "internal/bindings/posix/dynamic-loading";
using Posix_Stdlib :: #import "internal/bindings/posix/stdlib";
using Posix_Text :: #import "internal/bindings/posix/text";
using Posix_Files :: #import "internal/bindings/posix/files";
using Posix_Syscalls :: #import "internal/bindings/posix/syscalls";
using Posix_Mach :: #import "internal/bindings/posix/mach";
using Posix_Mach_Semaphore :: #import "internal/bindings/posix/mach_semaphore";
using Posix_System :: #import "internal/bindings/posix/system";
