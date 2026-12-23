// Reading the variables the program was started with, for `Extensions/System` and for modules that need a variable
// without the rest of it (running programs, libraries, the host).

// The value of the variable `name`, in temporary storage, and whether it is set. A name that cannot be looked up (an empty
// name or, on Windows, text that is not valid UTF-8) is not set.
read_variable :: (name: string) -> value: string, set: bool {
    #if OS == .WINDOWS {
        wide_name, ok := utf8_to_wide(name,, temp);
        if !ok return "", false;

        // The process's own environment: the C runtime's copy misses a `SetEnvironmentVariable`.
        // The size asked for counts the terminator, so it is 0 only for a name that is not set.
        size := GetEnvironmentVariableW(wide_name, null, 0);

        while size {
            buffer := NewArray(cast(s64) size, u16, initialize = false,, temp);

            SetLastError(xx 0);
            length := GetEnvironmentVariableW(wide_name, buffer.data, size);

            // An empty value is 0 long too, so only the error tells it from a variable removed since the size was asked.
            if !length && GetLastError() == ERROR_ENVVAR_NOT_FOUND return "", false;

            if length < size {
                buffer[length] = 0;
                value, converted := wide_to_utf8(buffer.data,, temp);

                return value, converted;
            }

            // Another thread made the value longer between the two calls: this is the size it needs now.
            size = length;
        }

        return "", false;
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

    Kernel :: #import "internal/bindings/windows-api/kernel";

    GetEnvironmentVariableW :: Kernel.GetEnvironmentVariableW;
    GetLastError :: Kernel.GetLastError;
    SetLastError :: Kernel.SetLastError;

    Errors :: #import "internal/bindings/windows-api/errors";

    ERROR_ENVVAR_NOT_FOUND :: Errors.ERROR_ENVVAR_NOT_FOUND;
} else {
    #import "internal/libc";
}
