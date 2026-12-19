// The machine's name, in temporary storage, or "" when the system will not say.
//
// ```jai,skip_on(wasm)
// assert(host_name().count >= 0);
// ```
host_name :: () -> string {
    return Sys.get_machinename();
}

// The name of the user running the program, in temporary storage, or "" when the system will not say.
//
// ```jai,skip_on(wasm)
// assert(user_name().count >= 0);
// ```
user_name :: () -> string {
    name, ok := Sys.get_username();
    if !ok return "";

    return name;
}

// The number the system gave the running program, which names it among the programs running now. It may be used again after
// the program ends.
//
// ```jai,skip_on(wasm)
// assert(process_id() > 0);
// ```
process_id :: () -> s64 {
    #if OS == .WINDOWS return Native.GetCurrentProcessId();
    else return Native.getpid();
}

#scope_file
Sys :: #import "System";
#if OS == .WINDOWS Native :: #import "internal/bindings/windows-api/kernel";
else Native :: #import "internal/bindings/posix/files";
