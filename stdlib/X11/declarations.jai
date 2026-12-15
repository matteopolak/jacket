// The Xlib declarations, one file for each CPU: records that hold `long`, such as `XEvent`, and the types `unsigned long`
// names have that CPU's size. They are generated from the X.Org headers read against the CPU's C library headers by
// tools/bindings/native/generate.py (docs/tools/native-bindings.md).

#if CPU == .X64 {
    #load "declarations/linux-x64.jai";
}

#if CPU == .ARM64 {
    #load "declarations/linux-arm64.jai";
}

#if ARCHITECTURE == .X86 {
    #load "declarations/linux-x86.jai";
}

#if ARCHITECTURE == .ARM {
    #load "declarations/linux-arm.jai";
}

#if ARCHITECTURE == .POWERPC64 {
    #load "declarations/linux-powerpc64.jai";
}

#if ARCHITECTURE == .S390X {
    #load "declarations/linux-s390x.jai";
}
