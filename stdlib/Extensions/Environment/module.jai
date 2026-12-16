// Reading the variables the program was started with.
//
// The values are text in the environment as the system hands it over; this module only reads. Setting variables is not
// part of it.
//
// ```jai,skip_on(wasm)
// assert(has_environment_variable("PATH"));
// assert(!has_environment_variable("JAI_DOC_SURELY_UNSET_VARIABLE"));
// ```

// The value of the environment variable `name`, in temporary storage, or "" when it is not set.
// On Windows the name and value go through UTF-16, so non-ASCII values come back as UTF-8.
//
// The string is valid until the temporary storage is reset: use `copy_string` to keep it. A name that is not set,
// and one that cannot be looked up (an empty name or, on Windows, text that is not valid UTF-8), give "" as well; use
// `has_environment_variable` to tell an empty value from an unset variable.
//
// ```jai,skip_on(wasm)
// assert(environment_variable("PATH").count > 0); // set on every desktop platform
// assert(environment_variable("JAI_DOC_SURELY_UNSET_VARIABLE") == "");
//
// kept := copy_string(environment_variable("PATH"));
// defer free(kept);
// assert(kept.count > 0);
// ```
environment_variable :: (name: string) -> string {
    value, _ := read_variable(name);
    return value;
}

// Whether `name` is set at all, which `environment_variable` does not say for a variable set to
// the empty string.
has_environment_variable :: (name: string) -> bool {
    _, set := read_variable(name);
    return set;
}

// The directory the repository's tools write generated test and benchmark data to, which tests and benches read it from:
// `JACKET_OUTPUT_DIR` when that is set and not empty, else the `target` folder of the checkout the standard library is in.
// A relative `JACKET_OUTPUT_DIR` is below that checkout, not the working directory, as the repository's tools and
// `jacket test` read it.
//
// The string is in temporary storage. Use it to find data that a `jacket test` or `jacket bench` setup builds, instead of
// spelling `target` in the path, which a relocated output directory breaks.
//
// ```jai,skip_on(wasm)
// assert(output_directory().count > 0);
// ```
output_directory :: () -> string {
    return resolve_output_directory(environment_variable("JACKET_OUTPUT_DIR"));
}

// The output directory for a `JACKET_OUTPUT_DIR` value of `over`: an absolute one as it is, a relative one below the
// checkout the standard library is in, and the `target` folder of that checkout for "". In temporary storage.
//
// ```jai,skip_on(wasm)
// assert(resolve_output_directory("out").count > "out".count);
// assert(resolve_output_directory("").count > 0);
// ```
resolve_output_directory :: (over: string) -> string {
    if !over.count return tprint("%../../../target", #filepath);
    if is_absolute_path(over) return over;

    return tprint("%../../../%", #filepath, over);
}

// `relative` below [output_directory], joined with `/`, in temporary storage.
//
// ```jai,skip_on(wasm)
// path := output_path("portable-tests/zip/a.zip");
// assert(path.count > "portable-tests/zip/a.zip".count);
// ```
output_path :: (relative: string) -> string {
    return tprint("%/%", output_directory(), relative);
}

// The directory for temporary files: `TMPDIR` when it is set and not empty, else `TEMP`, else the platform default
// (`/tmp`, or `C:/Windows/Temp` on Windows). The result has no trailing separator, so `tprint("%/name", dir)` is a
// path, and is in temporary storage.
//
// The directory is only named: it is not created and not checked. Windows programs usually find `TEMP` set; the
// default is the last resort when neither variable is.
//
// ```jai,skip_on(wasm)
// assert(temp_directory().count > 0);
// path := tprint("%/jai-doc-temp.txt", temp_directory());
// ```
temp_directory :: () -> string {
    return resolve_temp_directory(environment_variable("TMPDIR"), environment_variable("TEMP"));
}

// The temporary directory for the given `TMPDIR` and `TEMP` values: the first that is not empty, else the platform
// default, without trailing `/` or `\` (a bare root stays as it is). In temporary storage.
//
// ```jai
// assert(resolve_temp_directory("/var/a/", "/var/b") == "/var/a");
// assert(resolve_temp_directory("", "/var/b") == "/var/b");
// ```
resolve_temp_directory :: (tmpdir: string, windows_temp: string) -> string {
    chosen := tmpdir;

    if !chosen.count chosen = windows_temp;

    if !chosen.count {
        #if OS == .WINDOWS chosen = "C:/Windows/Temp";
        else chosen = "/tmp";
    }

    end := chosen.count;

    while end > 1 && (chosen[end - 1] == #char "/" || chosen[end - 1] == #char "\\") end -= 1;

    return copy_string(slice(chosen, 0, end),, temp);
}

#scope_file

#import "String";
#import "Basic";

#if OS == .WINDOWS {
    Windows :: #import "Windows";
    #import "Windows_Utf8";
} else {
    #import "internal/libc";
}

read_variable :: (name: string) -> value: string, set: bool {
    #if OS == .WINDOWS {
        wide_name, ok := utf8_to_wide(name,, temp);
        if !ok return "", false;

        wide_value := Windows._wgetenv(cast(*u16) wide_name);
        if !wide_value return "", false;

        value, converted := wide_to_utf8(cast(*u16) wide_value,, temp);

        return value, converted;
    } else {
        value := c_getenv(temp_c_string(name));
        if !value return "", false;

        return copy_string(to_string(value),, temp), true;
    }
}
