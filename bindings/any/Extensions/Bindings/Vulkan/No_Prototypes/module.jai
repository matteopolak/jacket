// vulkan 1.4.372, written by jacket from its recipe. Do not edit.

#if OS == .WINDOWS {
    #load "../declarations/windows.jai";
} else #if OS == .LINUX || OS == .ANDROID {
    #load "../declarations/linux.jai";
} else {
    #load "../declarations/macos.jai";
}
