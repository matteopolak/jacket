// Saves as files in a folder of the program's own.

#scope_module

folder_save :: (name: string, data: [] u8) -> Storage_Error {
    root := root_folder();

    if !root return .UNAVAILABLE;

    path := Fs.join(root, name,, temp);
    made := Fs.make_dir(Fs.parent(path), parents = true);

    if Fs.failed(made) return save_error(made);

    info, missing := Fs.stat(path, follow_links = false);

    // Deleting leaves folders behind; one that holds no save does not stand in the way of its name.
    if !Fs.failed(missing) && info.kind == .DIRECTORY remove_empty_folders(path);

    return save_error(Fs.write_all(path, data));
}

folder_load :: (name: string) -> [] u8, Storage_Error {
    root := root_folder();

    if !root return .[], .UNAVAILABLE;

    bytes, failure := Fs.read_all(Fs.join(root, name,, temp));

    if Fs.failed(failure) return .[], read_error(failure);

    return bytes, .NONE;
}

folder_delete :: (name: string) -> Storage_Error {
    root := root_folder();

    if !root return .UNAVAILABLE;

    path := Fs.join(root, name,, temp);
    _, failure := Fs.stat(path, follow_links = false);

    if Fs.failed(failure) return read_error(failure);
    // A folder, or a link to one, is not a save.
    if Fs.is_directory(path) return .NOT_FOUND;

    // Folders are left in place: removing one here would fail a save that another process is making into it.
    failure = Fs.erase(path);

    if Fs.failed(failure) return read_error(failure);

    return .NONE;
}

folder_list :: () -> [] string, Storage_Error {
    root := root_folder();

    if !root return .[], .UNAVAILABLE;
    if !Fs.exists(root) return .[], .NONE;

    names: [..] string;
    failure := Fs.walk(root, .{ recursive = true }, *names, (entry: *Fs.Entry, names: *[..] string) -> Fs.Walk_Step {
        if is_storage_name(entry.path) array_add(names, copy_string(entry.path));

        return .CONTINUE;
    });

    if Fs.failed(failure) {
        free_names(names);
        return .[], read_error(failure);
    }

    Sort.quick_sort(names, Sort.compare_strings);

    return names, .NONE;
}

#scope_file

// Removes `path` and the folders under it, keeping any that hold a file.
remove_empty_folders :: (path: string) {
    entries := Fs.list(path, .{ include_files = false, include_directories = true });

    defer Fs.free_entries(entries);

    for entries if it.kind == .DIRECTORY remove_empty_folders(Fs.join(path, it.path,, temp));

    Fs.erase(path);
}

// The folder saves go in, in temporary storage, or "" when the system has no place for one.
root_folder :: () -> string {
    #if OS == .ANDROID {
        base := App_Files.app_files_directory();
    } else {
        base := Fs.config_directory();
    }

    if !base return "";

    return Fs.join(base, NAME,, temp);
}

// A read of a name that is a folder, or lies under a file, finds nothing saved.
read_error :: (failure: Fs.Fs_Failure) -> Storage_Error {
    if failure.error == {
        case .NOT_FOUND; #through;
        case .NOT_A_DIRECTORY; #through;
        case .IS_A_DIRECTORY; return .NOT_FOUND;
        case;
    }

    return .FAILED;
}

save_error :: (failure: Fs.Fs_Failure) -> Storage_Error {
    if failure.error == {
        case .NONE; return .NONE;
        // A save would have to be a folder of another, or the other way round.
        case .EXISTS; #through;
        case .NOT_A_DIRECTORY; #through;
        case .IS_A_DIRECTORY; #through;
        case .TOO_LONG; return .BAD_NAME;
        case;
    }

    return ifx disk_full(failure.code) then Storage_Error.FULL else .FAILED;
}

// Whether the system's error number says there is no room or the quota is used up.
disk_full :: (code: s32) -> bool {
    #if OS == .WINDOWS {
        // ERROR_HANDLE_DISK_FULL, ERROR_DISK_FULL, ERROR_DISK_QUOTA_EXCEEDED
        return code == 39 || code == 112 || code == 1295;
    } else #if OS == .MACOS || OS == .IOS {
        return code == 28 || code == 69; // ENOSPC, EDQUOT
    } else {
        return code == 28 || code == 122; // ENOSPC, EDQUOT
    }
}

#import "Basic";
Fs :: #import "Extensions/File";
Sort :: #import "Sort";

#if OS == .ANDROID {
    App_Files :: #import "internal/app-files";
}
