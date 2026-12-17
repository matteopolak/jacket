// The libcurl declarations as the library itself sees them. Windows has its own: `long` is 32 bits there. Linux has one
// file for every CPU, read from each CPU's C library headers, with a block for each difference; the rest share
// `declarations.jai`.
#if OS == .WINDOWS {
    #load "../../../Curl/declarations/windows.jai";
} else #if OS == .LINUX {
    #load "../../../Curl/declarations/linux.jai";
} else {
    #load "../../../Curl/declarations.jai";
}
