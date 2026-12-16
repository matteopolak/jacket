// The Linux declarations that `declarations.jai` leaves out: what the library's always-loaded code never names. They
// are generated with the `core` file (docs/tools/native-bindings.md), so each names the types of the other.

#if OS == .LINUX && CPU == .X64 {
    #load "declarations/linux-x64.jai";
}

#if OS == .LINUX && CPU == .ARM64 {
    #load "declarations/linux-arm64.jai";
}

#if OS == .LINUX && ARCHITECTURE == .X86 {
    #load "declarations/linux-x86.jai";
}

#if OS == .LINUX && ARCHITECTURE == .ARM {
    #load "declarations/linux-arm.jai";
}

#if OS == .LINUX && ARCHITECTURE == .POWERPC64 {
    #load "declarations/linux-powerpc64.jai";
}

#if OS == .LINUX && ARCHITECTURE == .S390X {
    #load "declarations/linux-s390x.jai";
}
