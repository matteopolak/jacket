// Temporary files and folders. They are created, never guessed: each name is new, made so that two programs (or two calls)
// cannot get the same one.

// The folder for temporary files: `TMPDIR` when it is set and not empty, else `TEMP`, else the platform default (`/tmp`,
// or `C:/Windows/Temp` on Windows). It has no trailing separator, so `join(temp_root(), "name")` is a path. It is only
// named: it is not created or checked. In temporary storage.
//
// ```jai,skip_on(wasm)
// assert(temp_root().count > 0);
// ```
temp_root :: () -> string {
    return resolve_temp_root(Env.environment_variable("TMPDIR"), Env.environment_variable("TEMP"));
}

// The temporary folder for given `TMPDIR` and `TEMP` values: the first that is not empty, else the platform default,
// without a trailing `/` or `\` (a bare root stays as it is). In temporary storage.
//
// ```jai
// assert(resolve_temp_root("/var/a/", "/var/b") == "/var/a");
// assert(resolve_temp_root("", "/var/b") == "/var/b");
// ```
resolve_temp_root :: (tmpdir: string, windows_temp: string) -> string {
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

// Creates a new empty file named `prefix`, twelve random letters and digits, then `suffix`, in `folder` (`temp_root()` when
// empty), and returns it open for reading and writing. Where the system has owners the file is private to yours. The
// file is not removed by itself: call `remove_temp_file`.
//
// ```jai
// file, failure := make_temp_file("jai-doc-temp-file-", ".txt");
// assert(!failed(failure));
// defer remove_temp_file(*file);
// assert(extension(file.path) == "txt");
// assert(!failed(write_string(*file.stream, "scratch")));
// assert(exists(file.path));
// ```
make_temp_file :: (prefix := "", suffix := "", folder := "") -> Temp_File, Fs_Failure {
    base := ifx folder.count then folder else temp_root();

    for 0..99 {
        path := join(base, tprint("%1%2%3", prefix, temp_suffix(), suffix));
        handle, failure := sys_create_exclusive(path, true);

        if !failed(failure) {
            file: Temp_File;
            file.path = copy_string(path);
            file.stream.handle = handle;
            file.stream.readable = true;
            file.stream.writable = true;

            return file, .{};
        }

        if failure.error != .EXISTS return .{}, failure;
    }

    return .{}, .{ .EXISTS, 0, base };
}

// Creates a new empty folder named like `make_temp_file`'s files, private to your user where the system has owners.
//
// ```jai
// folder, failure := make_temp_dir("jai-doc-temp-dir-");
// assert(!failed(failure));
// defer remove_temp_dir(*folder);
// assert(is_directory(folder.path));
// ```
make_temp_dir :: (prefix := "", folder := "") -> Temp_Dir, Fs_Failure {
    base := ifx folder.count then folder else temp_root();

    for 0..99 {
        path := join(base, tprint("%1%2", prefix, temp_suffix()));
        failure := sys_make_private_dir(path);

        if !failed(failure) return .{ copy_string(path) }, .{};

        if failure.error != .EXISTS return .{}, failure;
    }

    return .{}, .{ .EXISTS, 0, base };
}

// Closes and deletes the file and frees its path. Safe to call twice.
remove_temp_file :: (file: *Temp_File) -> Fs_Failure {
    if file.path.count == 0 return .{};

    close(*file.stream);

    failure := sys_remove_file(file.path);

    free(file.path);
    file.path = "";

    return failure;
}

// Deletes the folder and everything in it and frees its path. Safe to call twice.
remove_temp_dir :: (folder: *Temp_Dir) -> Fs_Failure {
    if folder.path.count == 0 return .{};

    failure := remove_tree(folder.path);

    free(folder.path);
    folder.path = "";

    return failure;
}

#scope_module

Env :: #import "Extensions/System";

temp_name_state: u64;

// The constants of the splitmix64 generator, written as two halves because the language reads a bare literal as signed.
GOLDEN: u64 : (0x9E3779B9 << 32) | 0x7F4A7C15;
MIX_A: u64 : (0xBF58476D << 32) | 0x1CE4E5B9;
MIX_B: u64 : (0x94D049BB << 32) | 0x133111EB;

// Twelve letters and digits from a generator mixed with the clock, in temporary storage. Uniqueness comes from the system
// refusing a name that exists, not from this.
temp_suffix :: () -> string {
    if temp_name_state == 0 {
        nanoseconds, _ := to_nanoseconds(current_time_monotonic());

        temp_name_state = (cast(u64) nanoseconds) ^ GOLDEN;
    }

    alphabet := "abcdefghijklmnopqrstuvwxyz0123456789";
    result := alloc_string(12,, temp);

    for 0..11 {
        temp_name_state += GOLDEN;

        mixed := temp_name_state;
        mixed = (mixed ^ (mixed >> 30)) * MIX_A;
        mixed = (mixed ^ (mixed >> 27)) * MIX_B;
        mixed ^= (mixed >> 31);

        result[it] = alphabet[cast(s64) (mixed % 36)];
    }

    return result;
}
