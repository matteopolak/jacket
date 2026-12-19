// The program's surroundings: its environment variables, other programs it starts, and the machine it runs on.
//
// - `environment_variable`, `has_environment_variable` read the variables the program was started with. This module only
//   reads them; setting variables is not part of it.
// - `output_directory`, `output_path` find where the repository's tools keep generated data.
// - `run` starts a program, feeds it input, and returns how it ended with its output; every result is released with one
//   call, `free_run`. Not on wasm.
// - `replace_process` runs another program in place of this one, keeping the process id. Not on wasm.
// - `open_library`, `find_symbol` and `close_library` load a shared library and look up its procedures. Not on wasm.
// - `random_bytes` fills a buffer from the system's secure random generator. Not on wasm.
// - `host_name`, `user_name` name the machine and the user, and `process_id` the running program. Not on wasm. For the processor count see `Extensions/Io`.
// - `Instruction_Counter` counts the instructions the thread retires, where the machine gives a counter.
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

// Sets the environment variable `name` to `value` for this program and for the programs it starts afterwards, replacing
// an earlier value. Returns false when the name is empty or has an `=`, or the system refuses.
//
// Set variables before starting threads: a thread that reads the environment at the same moment can see a torn value.
//
// ```jai,only(linux, macos)
// assert(set_environment_variable("JAI_DOC_SET_VARIABLE", "copper"));
// assert(environment_variable("JAI_DOC_SET_VARIABLE") == "copper");
// assert(remove_environment_variable("JAI_DOC_SET_VARIABLE"));
// assert(!has_environment_variable("JAI_DOC_SET_VARIABLE"));
// ```
set_environment_variable :: (name: string, value: string) -> bool {
    if !name.count || contains(name, "=") return false;

    #if OS == .WINDOWS {
        wide_name, name_ok := utf8_to_wide(name,, temp);
        wide_value, value_ok := utf8_to_wide(value,, temp);
        if !name_ok || !value_ok return false;

        return put_wide_variable(cast(*u16) wide_name, cast(*u16) wide_value) == 0;
    } else {
        return c_setenv(temp_c_string(name), temp_c_string(value), 1) == 0;
    }
}

// Removes the environment variable `name`, so `has_environment_variable` says false. Returns false when the name is empty
// or has an `=`, or the system refuses; a variable that was not set is removed already and gives true.
//
// ```jai,only(linux, macos)
// assert(remove_environment_variable("JAI_DOC_SURELY_UNSET_VARIABLE"));
// ```
remove_environment_variable :: (name: string) -> bool {
    if !name.count || contains(name, "=") return false;

    #if OS == .WINDOWS {
        wide_name, ok := utf8_to_wide(name,, temp);
        if !ok return false;

        nothing: u16;
        return put_wide_variable(cast(*u16) wide_name, *nothing) == 0; // an empty value removes it
    } else {
        return c_unsetenv(temp_c_string(name)) == 0;
    }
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

#if OS != .WASM && OS != .NONE {
    #load "run.jai";
    #load "host.jai";
    #load "random.jai";
    #load "library.jai";
}

#load "instructions.jai";

#scope_file

#import "String";
#import "Basic";

#if OS == .WINDOWS {
    Windows :: #import "Windows";
    #import "Windows_Utf8";
} else {
    #import "internal/libc";
}

#if OS == .WINDOWS {
    // The C runtime's copy of the environment is the one `_wgetenv` reads; `SetEnvironmentVariableW` does not reach it.
    put_wide_variable :: (name: *u16, value: *u16) -> s32 #c_call #foreign Crt "_wputenv_s";
    Crt :: #library,system "ucrt";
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
