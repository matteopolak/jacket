// Bindings to NVIDIA Nsight Aftermath, which collects GPU crash dumps from Direct3D programs.
//
// `GFSDK_Aftermath_EnableGpuCrashDumps` turns on crash-dump collection before the device is created, and
// `GFSDK_Aftermath_DX12_Initialize` attaches it to a Direct3D 12 device.

#assert OS == .WINDOWS, "nvidia_aftermath requires its documented native platform";

#load "declarations.jai";
