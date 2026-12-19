// The program's surroundings: its environment variables, other programs it starts, and the machine it runs on.
//
// - `environment_variable`, `has_environment_variable` read the variables the program was started with. This module only
//   reads them; setting variables is not part of it.
// - `needs_declared`, `missing_device` tell a program whether the run promised a device (`JACKET_NEEDS`), so that a missing one fails instead of being skipped.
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

// Whether a run declares that its machine has the capability `name` (`gpu`, `audio_device`, `display`): the
// comma-separated list in the variable `JACKET_NEEDS`, spelled as the names of `jacket test --needs`, which gives the programs it runs the list it ran with. A program that
// needs the capability and finds it missing fails when this is true, and reports a skip otherwise; see `missing_device`.
//
// ```jai,skip_on(wasm)
// if !needs_declared("gpu") print("no GPU is promised here\n");
// ```
needs_declared :: (name: string) -> bool {
    return needs_listed(environment_variable("JACKET_NEEDS"), name);
}

// What a program that finds a device missing says. If the run declared the device (`need` in `JACKET_NEEDS`), this
// prints a failure line and returns true: the program must then fail. Otherwise it prints that `what` was skipped and
// returns false.
//
// - need: the capability, such as "gpu" or "audio_device".
// - what: the check that could not run, such as "GPU readback".
//
// ```jai,skip_on(wasm)
// if missing_device("gpu", "GPU readback") exit(1);
// ```
missing_device :: (need: string, what: string) -> bool {
    if needs_declared(need) {
        print("FAIL: % needs the % this run declares, and there is none\n", what, need);
        return true;
    }

    print("skip: % (no % here; JACKET_NEEDS=% makes this a failure)\n", what, need, need);

    return false;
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
    #import "Windows_Utf8";
} else {
    #import "internal/libc";
}

#if OS == .WINDOWS {
    // The C runtime's wide environment lookup, declared here so that the program does not load every Windows declaration for it.
    _wgetenv :: (name: *u16) -> *u16 #c_call #foreign Crt;
    Crt :: #library,system "ucrt"; @native(external)
}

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

// Whether `name` is one of the comma-separated names in `list`, ignoring spaces around each.
needs_listed :: (list: string, name: string) -> bool {
    if !name.count return false;

    first := 0;

    for 0..list.count {
        if it < list.count && list[it] != #char "," continue;

        start := first;
        end := it;

        while start < end && list[start] == #char " " start += 1;
        while end > start && list[end - 1] == #char " " end -= 1;

        if end - start == name.count && string.{ end - start, list.data + start } == name return true;

        first = it + 1;
    }

    return false;
}
