// Loads the declarations for the target's CPU. The files in declarations/ are generated from the
// MinGW-w64 headers by tools/bindings/native/generate.py (docs/tools/native-bindings.md), one for each
// CPU because the thread context `CONTEXT` and its constants differ.

#if CPU == .X64 {
    #load "declarations/windows-x64.jai";
}

#if CPU == .ARM64 {
    #load "declarations/windows-arm64.jai";
}
