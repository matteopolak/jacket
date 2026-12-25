// gl 2026.10.6-6af574a1, written by jacket from its recipe. Do not edit.

#if OS == .WINDOWS {
    #load "declarations/windows.jai";
} else #if OS == .LINUX || OS == .ANDROID {
    #load "declarations/linux.jai";
} else {
    #load "declarations/macos.jai";
}
#if OS == .WINDOWS {
    #load "all_procedures/windows.jai";
} else #if OS == .LINUX || OS == .ANDROID {
    #load "all_procedures/linux.jai";
} else {
    #load "all_procedures/macos.jai";
}
#load "procedures.jai";
