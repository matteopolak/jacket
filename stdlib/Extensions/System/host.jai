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

#scope_file
Sys :: #import "System";
