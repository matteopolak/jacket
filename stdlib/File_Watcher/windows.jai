#scope_module
Windows_Api :: #import "internal/bindings/windows-api/kernel";
Windows_Api_Errors :: #import "internal/bindings/windows-api/errors";
F :: #import "File";
Text :: #import "internal/files/windows-text";
Event_Records :: #import "internal/watching/event-records";

// Opaque public pointers refer to these actual native operation records.
Directory_Info :: struct {
    next: *Directory_Info;
    path: string;
    handle: Windows_Api.HANDLE = Windows_Api.INVALID_HANDLE_VALUE;
    event: Windows_Api.HANDLE;
    operation: Windows_Api.OVERLAPPED;
    buffer: *u8;
    capacity: s32;
    pending: bool;
}

// WinError.h values and signature are verified against official Microsoft SDK
// documentation; these private bindings do not extend the Windows facade.
ERROR_OPERATION_ABORTED :: 995;
ERROR_ACCESS_DENIED :: 5;
ERROR_IO_INCOMPLETE :: 996;
ERROR_NOTIFY_ENUM_DIR :: 1022;
ERROR_NOT_FOUND :: 1168;

backend_init :: (watcher: *$T/File_Watcher, state: *State) -> bool {
    watcher.directories.allocator = state.owner;
    return true; // No OS operation exists until a directory is registered.
}

report_windows :: (operation: string, error: u32) {
    message := B.sprint("File_Watcher % failed (Win32 %)", operation, error);
    defer B.free(message);
    report_error(message);
}

arm_directory :: (watcher: *$T/File_Watcher, info: *Directory_Info) -> bool {
    B.assert(!info.pending);
    info.operation = .{};
    info.operation.hEvent = info.event;
    mask: u32 = Windows_Api.FILE_NOTIFY_CHANGE_FILE_NAME | Windows_Api.FILE_NOTIFY_CHANGE_DIR_NAME | Windows_Api.FILE_NOTIFY_CHANGE_ATTRIBUTES | Windows_Api.FILE_NOTIFY_CHANGE_SIZE | Windows_Api.FILE_NOTIFY_CHANGE_LAST_WRITE | Windows_Api.FILE_NOTIFY_CHANGE_SECURITY;
    returned: u32;
    result := Windows_Api.ReadDirectoryChangesW(info.handle, info.buffer, cast(u32) info.capacity, ifx watcher.watch_recursively then Windows_Api.BOOL.TRUE else .FALSE, mask, *returned, *info.operation, null);

    if !result && cast(u32) Windows_Api.GetLastError() != Windows_Api_Errors.ERROR_IO_PENDING {
        report_windows("ReadDirectoryChangesW", cast(u32) Windows_Api.GetLastError());
        return false;
    }

    info.pending = true;

    return true;
}

retire_directory :: (info: *Directory_Info) -> bool {
    if info.pending {
        if !Windows_Api.CancelIoEx(info.handle, *info.operation) {
            error := cast(u32) Windows_Api.GetLastError();
            if error != ERROR_NOT_FOUND {
                report_windows("CancelIoEx", error);
                return false;
            }
        }

        transferred: u32;
        if !Windows_Api.GetOverlappedResult(info.handle, *info.operation, *transferred, 1) {
            error := cast(u32) Windows_Api.GetLastError();
            if error == ERROR_IO_INCOMPLETE {
                report_windows("GetOverlappedResult cancellation incomplete", error);
                return false;
            }

            // A deleted folder's read has failed already, with access denied.
            if error != ERROR_OPERATION_ABORTED && error != ERROR_ACCESS_DENIED report_windows("GetOverlappedResult canceled operation", error);
        }

        info.pending = false;
    }

    if info.handle != Windows_Api.INVALID_HANDLE_VALUE {
        if !Windows_Api.CloseHandle(info.handle) {
            report_windows("CloseHandle directory", cast(u32) Windows_Api.GetLastError());
            return false;
        }

        info.handle = Windows_Api.INVALID_HANDLE_VALUE;
    }

    if info.event {
        if !Windows_Api.CloseHandle(info.event) {
            report_windows("CloseHandle event", cast(u32) Windows_Api.GetLastError());
            return false;
        }

        info.event = null;
    }

    return true;
}

backend_add_directory :: (watcher: *$T/File_Watcher, state: *State, path: string) -> bool {
    absolute, valid := F.get_absolute_path(path);
    if !valid return false;

    defer B.free(absolute);
    for *byte: absolute if byte.* == #char "\\" byte.* = #char "/";
    for existing: watcher.directories if existing.path == absolute return true;

    native := Text.utf16_path(absolute);
    if !native return false;

    defer B.free(native);
    info := state.spare_directory;
    if info state.spare_directory = info.next;
    else info = cast(*Directory_Info) Pool.get(state.pool, size_of(Directory_Info));
    if !info return false;

    info.* = .{};
    info.path = B.copy_string(absolute);
    if !info.path {
        info.next = state.spare_directory;
        state.spare_directory = info;
        return false;
    }

    // Publish ownership before acquiring handles; a failed native close can then
    // retain this record for deinit retry without losing an OS operation.
    B.array_add(*watcher.directories, info);
    info.capacity = watcher.buffer_size;
    info.buffer = cast(*u8) state.owner.proc(.ALLOCATE, info.capacity, 0, null, state.owner.data);
    if !info.buffer {
        release_directory(watcher, state, info);
        return false;
    }

    info.handle = Windows_Api.CreateFileW(native, Windows_Api.FILE_LIST_DIRECTORY, Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE, null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS | Windows_Api.FILE_FLAG_OVERLAPPED, null);
    if info.handle == Windows_Api.INVALID_HANDLE_VALUE {
        report_windows("CreateFileW directory", cast(u32) Windows_Api.GetLastError());
        release_directory(watcher, state, info);
        return false;
    }

    info.event = Windows_Api.CreateEventW(null, 1, 0, null);
    if !info.event || !arm_directory(watcher, info) {
        if !info.event report_windows("CreateEventW", cast(u32) Windows_Api.GetLastError());
        release_directory(watcher, state, info);
        return false;
    }

    return true;
}

release_directory :: (watcher: *$T/File_Watcher, state: *State, info: *Directory_Info) {
    if !retire_directory(info) {
        state.failed = true;
        return;
    }

    if info.buffer state.owner.proc(.FREE, 0, info.capacity, info.buffer, state.owner.data);

    info.buffer = null;
    B.free(info.path);
    info.path = "";

    for watcher.directories if it == info {
        B.array_ordered_remove_by_index(*watcher.directories, it_index);
        break;
    }

    info.next = state.spare_directory;
    state.spare_directory = info;
}

// Whether the folder `info` reads has been deleted: its reads then fail for good.
directory_is_deleted :: (info: *Directory_Info) -> bool {
    standard: Windows_Api.FILE_STANDARD_INFO;
    if !Windows_Api.GetFileInformationByHandleEx(info.handle, .FileStandardInfo, *standard, size_of(Windows_Api.FILE_STANDARD_INFO)) return true;

    // Windows deletes a folder by name at once where it can, leaving it without a link instead of pending.
    return standard.DeletePending != 0 || standard.NumberOfLinks == 0;
}

classify_windows :: (action: u32) -> File_Change_Event {
    if action == Windows_Api.FILE_ACTION_ADDED return .ADDED;
    if action == Windows_Api.FILE_ACTION_REMOVED return .REMOVED;
    if action == Windows_Api.FILE_ACTION_MODIFIED return .MODIFIED | .ATTRIBUTES_CHANGED;
    if action == Windows_Api.FILE_ACTION_RENAMED_OLD_NAME return .MOVED | .MOVED_FROM;
    if action == Windows_Api.FILE_ACTION_RENAMED_NEW_NAME return .MOVED | .MOVED_TO;

    return .SCAN_CHILDREN | .MODIFIED;
}

backend_drain :: (watcher: *$T/File_Watcher, state: *State) -> bool {
    index := 0;

    while index < watcher.directories.count {
        info := watcher.directories[index];

        index += 1;

        if !info.pending {
            report_error("File_Watcher directory has no active read");
            return false;
        }

        // A deleted folder is reported and let go; the other folders are still watched. Its read may never complete.
        if directory_is_deleted(info) {
            if !queue_event(state, info.path, .REMOVED) return false;

            index -= 1;
            release_directory(watcher, state, info);

            if state.failed return false;

            continue;
        }

        transferred: u32;
        result := Windows_Api.GetOverlappedResult(info.handle, *info.operation, *transferred, 0);
        error := ifx result then cast(u32) 0 else cast(u32) Windows_Api.GetLastError();

        if !result && error == ERROR_IO_INCOMPLETE continue;

        info.pending = false;

        if !result && error != ERROR_NOTIFY_ENUM_DIR {
            report_windows("GetOverlappedResult", error);
            return false;
        }

        if !result || transferred == 0 {
            if !queue_event(state, info.path, .SCAN_CHILDREN | .MODIFIED) return false;
        } else {
            if transferred > cast(u32) info.capacity {
                report_error("File_Watcher invalid Windows notification extent");
                return false;
            }

            data: [] u8 = .{ cast(s64) transferred, info.buffer };
            cursor: s64;

            while cursor < data.count {
                record, next, valid := Event_Records.windows_record(data, cursor);
                if !valid {
                    report_error("File_Watcher malformed Windows notification");
                    return false;
                }

                cursor = next;
                name, converted := Text.from_utf16(cast(*u16) record.name.data, cast(s32) (record.name.count / 2));
                if !converted {
                    report_windows("notification UTF-16 conversion", cast(u32) Windows_Api.GetLastError());
                    return false;
                }

                defer B.free(name);
                for *byte: name if byte.* == #char "\\" byte.* = #char "/";

                path := join_path(info.path, name);

                defer B.free(path);
                if !queue_event(state, path, classify_windows(record.flags)) return false;
            }
        }

        if !arm_directory(watcher, info) return false;
    }

    return true;
}

backend_active :: (watcher: *$T/File_Watcher) -> bool {
    return watcher.directories.count > 0;
}

backend_deinit :: (watcher: *$T/File_Watcher, state: *State) -> bool {
    released := true;

    for info: watcher.directories {
        if !retire_directory(info) {
            released = false;
            continue;
        }

        if info.buffer state.owner.proc(.FREE, 0, info.capacity, info.buffer, state.owner.data);

        info.buffer = null;
        B.free(info.path);
        info.path = "";
    }

    if !released return false;

    B.array_free(watcher.directories);

    return true;
}
