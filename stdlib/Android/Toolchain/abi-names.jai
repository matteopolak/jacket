// Returns the Android ABI folder name for `cpu_target`: `x86_64` or `arm64-v8a`; any other CPU fails an
// assertion.
// Sources: [@code-72, build.jai:341], [@code-238, build.jai:460], [@code-118, build.jai:85]
get_android_project_jni_architecture_name :: (cpu_target: CPU_Tag) -> string {
    if cpu_target == .X64 return "x86_64";
    if cpu_target == .ARM64 return "arm64-v8a";
    B.assert(false, "Android NDK ABI is unavailable for this CPU");
    return "";
}

#scope_file
B :: #import "Basic";
