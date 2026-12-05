#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_module
tool_environment :: (variable: string) -> string {
    #if OS == .WINDOWS {
        W :: #import "Windows_Utf8";
        name, converted := W.utf8_to_wide(variable);

        defer free(name);
        if !converted return "";

        capacity := java_get_environment(name, null, 0);
        if capacity == 0 || capacity > 2147483647 return "";

        buffer := cast(*u16) alloc(cast(s64) capacity * 2);
        if !buffer return "";

        defer free(buffer);
        count := java_get_environment(name, buffer, capacity);
        // Environment mutation during the query must not expose partial output.
        if count == 0 || count >= capacity return "";

        value, valid := W.wide_to_utf8(buffer, cast(s32) count);
        if valid return value;

        free(value);

        return "";
    } else {
        name := to_c_string(variable);

        defer free(name);
        value := java_get_environment(name);
        if !value return "";

        count: s64;
        while value[count] != 0 count += 1;

        return copy_string(.{ count, value });
    }
}

#scope_file
#if OS == .WINDOWS {
    java_environment_library :: #system_library "kernel32"; @native(external)
    java_get_environment :: (lpName: *u16, lpBuffer: *u16, nSize: u32) -> u32 #foreign java_environment_library "GetEnvironmentVariableW";
} else {
    java_environment_library :: #system_library "libc"; @native(external)
    java_get_environment :: (name: *u8) -> *u8 #foreign java_environment_library "getenv";
}
