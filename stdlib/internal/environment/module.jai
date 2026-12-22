// Reading the variables the program was started with, for `Extensions/System` and for modules that need a variable
// without the rest of it (running programs, libraries, the host).

// The value of the variable `name`, in temporary storage, and whether it is set. A name that cannot be looked up (an empty
// name or, on Windows, text that is not valid UTF-8) is not set.
read_variable :: (name: string) -> value: string, set: bool {
    #if OS == .WINDOWS {
        wide_name, ok := utf8_to_wide(name,, temp);
        if !ok return "", false;

        wide_value := _wgetenv(cast(*u16) wide_name);
        if !wide_value return "", false;

        value, converted := wide_to_utf8(cast(*u16) wide_value,, temp);

        return value, converted;
    } else {
        value := c_getenv(temp_c_string(name));
        if !value return "", false;

        return copy_string(to_string(value),, temp), true;
    }
}

#scope_file
#import "Basic";

#if OS == .WINDOWS {
    #import "Windows_Utf8";

    // The C runtime's wide environment lookup, from a module of its own so that the program does not load every Windows declaration for it.
    Crt_Api :: #import "internal/bindings/c-runtime-windows";

    _wgetenv :: Crt_Api._wgetenv;
} else {
    #import "internal/libc";
}
