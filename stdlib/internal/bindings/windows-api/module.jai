// The Windows API declarations as the library itself sees them: a project that ships its own
// Windows module never reaches the library internals through it.
#assert OS == .WINDOWS, "These bindings require their native platform";

// Each part of the declarations (`internal/bindings/windows-api/<part>`, one for each group of headers) is imported
// here, so `#import "Windows"` names everything the headers declare. The library's own code imports just the parts it
// uses.
using Windows_Api_Types :: #import "internal/bindings/windows-api/types";
using Windows_Api_Profile :: #import "internal/bindings/windows-api/profile";
using Windows_Api_Errors :: #import "internal/bindings/windows-api/errors";
using Windows_Api_Enums :: #import "internal/bindings/windows-api/enums";
using Windows_Api_Kernel :: #import "internal/bindings/windows-api/kernel";
using Windows_Api_Process_Tools :: #import "internal/bindings/windows-api/process-tools";
using Windows_Api_Shell_Api :: #import "internal/bindings/windows-api/shell-api";
using Windows_Api_Gdi :: #import "internal/bindings/windows-api/gdi";
using Windows_Api_Crypto :: #import "internal/bindings/windows-api/crypto";
using Windows_Api_Network :: #import "internal/bindings/windows-api/network";
using Windows_Api_Com :: #import "internal/bindings/windows-api/com";
using Windows_Api_User :: #import "internal/bindings/windows-api/user";
using Windows_Api_Devices :: #import "internal/bindings/windows-api/devices";

#load "../../../Windows/helpers.jai";
