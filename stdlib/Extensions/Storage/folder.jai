// Saves as files in a folder of the program's own.

#scope_module

folder_save :: (name: string, data: [] u8) -> Storage_Error {
    root := root_folder();

    if !root return .UNAVAILABLE;

    path := Fs.join(root, name,, temp);
    made := Fs.make_dir(Fs.parent(path), parents = true);

    if Fs.failed(made) return save_error(made);

    // Folders that hold nothing are not saves, so they give way to one.
    info, stat_failure := Fs.stat(path, follow_links = false);

    if !Fs.failed(stat_failure) && info.kind == .DIRECTORY remove_empty_folders(path);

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

    // Its folders stay: another save may be on its way into them.
    failure = Fs.erase(path);

    if Fs.failed(failure) return read_error(failure);

    return .NONE;
}

folder_list :: () -> [] string, Storage_Error {
    root := root_folder();

    if !root return .[], .UNAVAILABLE;
    if !Fs.exists(root) return .[], .NONE;

    names: [..] string;
    above: [..] string;

    failure := list_folder(root, "", *above, *names);

    array_free(above);

    if Fs.failed(failure) {
        free_names(names);
        return .[], read_error(failure);
    }

    Sort.quick_sort(names, Sort.compare_strings);

    return names, .NONE;
}

#scope_file

// Adds the names saved in `folder`, each after `prefix`. Saving and loading go through links, so
// this does too: a link to a file is a save and a link to a folder is one to look in, except when
// it leads back to a folder in `above`, which holds the ones being listed.
list_folder :: (folder: string, prefix: string, above: *[..] string, names: *[..] string) -> Fs.Fs_Failure {
    #if OS != .WASM {
        for above.* {
            same := Fs.same_file(it, folder);

            if same return .{};
        }
    }

    entries, failure, _ := Fs.list(folder, .{ include_directories = true });

    defer Fs.free_entries(entries);

    if Fs.failed(failure) return failure;

    array_add(above, folder);
    defer above.count -= 1;

    for entries {
        path := copy_string(Fs.join(folder, it.name));

        defer free(path);

        name := copy_string(ifx prefix.count then tprint("%/%", prefix, it.name) else it.name);
        kind := it.kind;

        if kind == .LINK {
            info, stat_failure := Fs.stat(path);

            // A link to nothing is not a save.
            kind = ifx Fs.failed(stat_failure) then Fs.Kind.OTHER else info.kind;

            #if OS == .WASM {
                // WASI cannot tell that two folders are one, so a loop of links would not be noticed.
                if kind == .DIRECTORY kind = .OTHER;
            }
        }

        if kind == .DIRECTORY {
            failure = list_folder(path, name, above, names);
            free(name);

            if Fs.failed(failure) return failure;
        } else if (it.kind != .LINK || kind == .FILE) && is_storage_name(name) {
            array_add(names, name);
        } else {
            free(name);
        }
    }

    return .{};
}

// Removes `folder` and what is in it when that is only folders and the temporary files of saves
// that never finished. Each folder's removal fails when it is not empty, so a save that arrives
// meanwhile is never removed.
remove_empty_folders :: (folder: string) {
    Found :: struct {
        folder: string;
        folders: [..] string;
        leftovers: [..] string;
        saved: bool;
    }

    // The walk reuses temporary storage as it goes, so the paths are not kept there.
    found := Found.{ folder = folder };

    defer {
        for found.folders free(it);
        array_free(found.folders);
        for found.leftovers free(it);
        array_free(found.leftovers);
    }

    failure := Fs.walk(folder, .{ recursive = true, include_directories = true }, *found, (entry: *Fs.Entry, found: *Found) -> Fs.Walk_Step {
        path := copy_string(Fs.join(found.folder, entry.path));

        if entry.kind == .DIRECTORY {
            array_add(*found.folders, path);
        } else if entry.kind == .FILE && is_temporary_name(Fs.file_name(path)) {
            array_add(*found.leftovers, path);
        } else {
            free(path);
            found.saved = true;

            return .STOP;
        }

        return .CONTINUE;
    });

    if Fs.failed(failure) || found.saved return;

    for found.leftovers Fs.erase(it);

    // A folder comes before what is in it, so backwards empties from the bottom.
    for < found.folders Fs.erase(it);

    Fs.erase(folder);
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
