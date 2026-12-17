// test: only(.LINUX)
// Ours: the size of each Nsight Aftermath declaration on the CPU it is compiled for.
// The SDK pads the pointer of a SPIR-V code record to 64 bits (`ptr_align_pData`), so the size that follows it is at the same offset on every CPU.
// The sizes are checked while compiling, so a check for another CPU (`jaic -check -target ...`) checks that CPU's declarations.
#import "Basic";
#import "nvidia_aftermath";

#assert offset_of(GFSDK_Aftermath_SpirvCode, "size") == 8;

main :: () {
    print("ok\n");
}

//= stdout
//| ok
