// Runs `keytool` and `apksigner` with a keystore password that never appears on their command line.
#scope_module

// Names the environment variable a keystore password reaches `keytool` (`-storepass:env`) and `apksigner`
// (`--ks-pass env:`) through.
ANDROID_KEYSTORE_PASSWORD_VARIABLE :: "JACKET_ANDROID_KEYSTORE_PASSWORD";

// Runs `arguments` with `password` in [ANDROID_KEYSTORE_PASSWORD_VARIABLE], and removes the variable again.
//
// The arguments name the variable instead of the password, because a command line is visible to every user
// of the machine and an environment is not. Returns what `run_command` returns, with the output captured;
// `verbose` also prints it. The variable is set in this process's environment, which its threads share, so
// two tools started at once with different passwords race.
android_run_with_password :: (arguments: [] string, password: string, verbose := false) -> Password_Process.Process_Result, output: string, errors: string, timed_out: bool {
    name := to_c_string(ANDROID_KEYSTORE_PASSWORD_VARIABLE);
    value := to_c_string(password);

    // Not `""`: the caller frees the captured strings, also on failure.
    none: string;

    defer free(name);

    defer {
        memset(value, 0, password.count);
        free(value);
    }

    if !password_set(name, value) return .{ type = .FAILED_TO_LAUNCH }, none, none, false;

    defer password_set(name, null);

    result, output, errors, timed_out := Password_Process.run_command(..arguments, capture_and_return_output = true, print_captured_output = verbose);

    return result, output, errors, timed_out;
}

#scope_file
Password_Process :: #import "Process";

// Sets the variable `name` to `value`, or removes it when `value` is null.
password_set :: (name: *u8, value: *u8) -> bool {
    #if OS == .WINDOWS return SetEnvironmentVariableA(name, value) != 0;
    else {
        if value return password_setenv(name, value, 1) == 0;
        return password_unsetenv(name) == 0;
    }
}

#if OS == .WINDOWS {
    password_kernel32 :: #system_library "kernel32"; @native(external)
    SetEnvironmentVariableA :: (name: *u8, value: *u8) -> s32 #foreign password_kernel32;
} else {
    password_libc :: #system_library "libc"; @native(external)
    password_setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign password_libc "setenv";
    password_unsetenv :: (name: *u8) -> s32 #foreign password_libc "unsetenv";
}
