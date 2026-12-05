#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_module
// The environment variable that carries the keystore password to `keytool` (`-storepass:env`) and to
// `apksigner` (`--ks-pass env:`).
ANDROID_KEYSTORE_PASSWORD_VARIABLE :: "JACKET_ANDROID_KEYSTORE_PASSWORD";

// Runs `arguments` with `password` stored in [ANDROID_KEYSTORE_PASSWORD_VARIABLE], then removes the variable.
//
// The command line names the variable and never holds the password, because other users of the machine can read
// command lines and cannot read this process's environment. The result is `run_command`'s, with output
// captured (and printed too when `verbose` is set). The variable lives in the environment of the whole process,
// so two tools started at once with different passwords race.
run_with_keystore_password :: (arguments: [] string, password: string, verbose := false) -> Env_Process.Process_Result, output: string, errors: string, timed_out: bool {
    name := to_c_string(ANDROID_KEYSTORE_PASSWORD_VARIABLE);
    value := to_c_string(password);

    // Empty strings stay unallocated: the caller frees the captured output even when this fails.
    none: string;

    defer free(name);

    defer {
        memset(value, 0, password.count);
        free(value);
    }

    if !set_env_var(name, value) return .{ type = .FAILED_TO_LAUNCH }, none, none, false;

    defer set_env_var(name, null);

    result, output, errors, timed_out := Env_Process.run_command(..arguments, capture_and_return_output = true, print_captured_output = verbose);

    return result, output, errors, timed_out;
}

Env_Process :: #import "Process";

// Sets the environment variable `name` to `value`, or removes it when `value` is null.
set_env_var :: (name: *u8, value: *u8) -> bool {
    #if OS == .WINDOWS return SetEnvironmentVariableA(name, value) != 0;
    else {
        if value return c_setenv(name, value, 1) == 0;
        return c_unsetenv(name) == 0;
    }
}

#scope_file
#if OS == .WINDOWS {
    env_kernel32 :: #system_library "kernel32"; @native(external)
    SetEnvironmentVariableA :: (name: *u8, value: *u8) -> s32 #foreign env_kernel32;
} else {
    env_libc :: #system_library "libc"; @native(external)
    c_setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign env_libc "setenv";
    c_unsetenv :: (name: *u8) -> s32 #foreign env_libc "unsetenv";
}
