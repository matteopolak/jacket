// Bindings to NVIDIA Nsight Aftermath, which collects GPU crash dumps from Direct3D 11, Direct3D 12 and Vulkan programs.
//
// `GFSDK_Aftermath_EnableGpuCrashDumps` turns on crash-dump collection before the device is created, and
// `GFSDK_Aftermath_DX12_Initialize` attaches it to a Direct3D 12 device. The Direct3D entry points exist on
// Windows only; the Vulkan ones are on both systems. The Aftermath library has to be installed with the NVIDIA SDK.

#assert OS == .WINDOWS || OS == .LINUX, "nvidia_aftermath requires its documented native platform";

// One file for every system, with each difference between Windows, the Linux CPUs and the rest in an `#if` block.
#load "declarations.jai";
