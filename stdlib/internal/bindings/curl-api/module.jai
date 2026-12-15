// The libcurl declarations as the library itself sees them. Windows has its own: `long` is 32 bits there. Linux has one
// for each CPU, read from that CPU's C library headers; the rest share `declarations.jai`.
#if OS == .WINDOWS {
    #load "../../../Curl/declarations/windows.jai";
} else #if OS == .LINUX && CPU == .X64 {
    #load "../../../Curl/declarations/linux-x64.jai";
} else #if OS == .LINUX && CPU == .ARM64 {
    #load "../../../Curl/declarations/linux-arm64.jai";
} else #if OS == .LINUX && ARCHITECTURE == .X86 {
    #load "../../../Curl/declarations/linux-x86.jai";
} else #if OS == .LINUX && ARCHITECTURE == .ARM {
    #load "../../../Curl/declarations/linux-arm.jai";
} else #if OS == .LINUX && ARCHITECTURE == .POWERPC64 {
    #load "../../../Curl/declarations/linux-powerpc64.jai";
} else #if OS == .LINUX && ARCHITECTURE == .S390X {
    #load "../../../Curl/declarations/linux-s390x.jai";
} else {
    #load "../../../Curl/declarations.jai";
}
