#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_module
// Returns a copy of environment variable `variable`, or an empty string when it is unset or unreadable.
env_value :: (variable: string) -> string {
    #if OS == .WINDOWS {
        W :: #import "Windows_Utf8";
        name, converted := W.utf8_to_wide(variable);

        defer free(name);
        if !converted return "";

        capacity := Windows_Api.GetEnvironmentVariableW(name, null, 0);
        if capacity == 0 || capacity > 2147483647 return "";

        buffer := cast(*u16) alloc(cast(s64) capacity * 2);
        if !buffer return "";

        defer free(buffer);
        count := Windows_Api.GetEnvironmentVariableW(name, buffer, capacity);
        // The variable changed between the two calls; drop the partial result.
        if count == 0 || count >= capacity return "";

        value, valid := W.wide_to_utf8(buffer, cast(s32) count);
        if valid return value;

        free(value);

        return "";
    } else {
        name := to_c_string(variable);

        defer free(name);
        value := os_getenv(name);
        if !value return "";

        count: s64;
        while value[count] != 0 count += 1;

        return copy_string(.{ count, value });
    }
}

#scope_file
#if OS == .WINDOWS {
    Windows_Api :: #import "internal/bindings/windows-api/kernel";
} else {
    env_library :: #system_library "libc"; @native(external)
    os_getenv :: (name: *u8) -> *u8 #foreign env_library "getenv";
}
