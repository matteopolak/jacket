// The libcurl declarations as the library itself sees them. Windows has its own: `long` is 32 bits there.
#if OS == .WINDOWS {
    #load "../../../Curl/declarations/windows.jai";
} else {
    #load "../../../Curl/declarations.jai";
}
