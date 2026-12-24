// The Windows side: the Win32 file calls, with paths converted to UTF-16 and results to UTF-8.

#scope_module

Windows_Api :: #import "internal/bindings/windows-api/kernel";
Windows_Api_Errors :: #import "internal/bindings/windows-api/errors";
Text :: #import "internal/files/windows-text";

HANDLE :: Windows_Api.HANDLE;

W_FILE_NOT_FOUND :: 2;
W_PATH_NOT_FOUND :: 3;
W_ACCESS_DENIED :: 5;
W_NOT_SAME_DEVICE :: 17;
W_FILE_EXISTS :: 80;
W_INVALID_PARAMETER :: 87;
W_BROKEN_PIPE :: 109;
W_BUFFER_OVERFLOW :: 111;
W_INSUFFICIENT_BUFFER :: 122;
W_DIR_NOT_EMPTY :: 145;
W_ALREADY_EXISTS :: 183;
W_FILENAME_EXCED_RANGE :: 206;
W_DIRECTORY :: 267;
W_SHARING_VIOLATION :: 32;
W_PRIVILEGE_NOT_HELD :: 1314;

// The access right to add at the end of a file and nothing else (`FILE_APPEND_DATA`): every write then goes to the end.
W_FILE_APPEND_DATA: u32 : 0x0004;
W_FILE_WRITE_ATTRIBUTES: u32 : 0x0100;
W_DIRECTORY_NAME_INVALID :: 267;
W_CANT_RESOLVE_FILENAME :: 1921;

classify :: (code: s32) -> Fs_Error {
    if code == {
        case W_FILE_NOT_FOUND; return .NOT_FOUND;
        case W_PATH_NOT_FOUND; return .NOT_FOUND;
        case W_ACCESS_DENIED; return .DENIED;
        case W_SHARING_VIOLATION; return .DENIED;
        case W_PRIVILEGE_NOT_HELD; return .DENIED;
        case W_NOT_SAME_DEVICE; return .CROSS_DEVICE;
        case W_FILE_EXISTS; return .EXISTS;
        case W_ALREADY_EXISTS; return .EXISTS;
        case W_DIR_NOT_EMPTY; return .NOT_EMPTY;
        case W_DIRECTORY; return .NOT_A_DIRECTORY;
        case W_FILENAME_EXCED_RANGE; return .TOO_LONG;
        case W_INVALID_PARAMETER; return .INVALID;
        case W_CANT_RESOLVE_FILENAME; return .LOOP;
    }

    return .OTHER;
}

system_failure :: (path: string) -> Fs_Failure {
    code := cast(s32) Windows_Api.GetLastError();

    return .{ classify(code), code, path };
}

// A path as UTF-16 that the caller frees, or null (and a failure) when it is not valid text.
wide :: (path: string) -> *u16 {
    return Text.utf16_path(path);
}

invalid_path :: (path: string) -> Fs_Failure {
    return .{ .INVALID, 0, path };
}

sys_open :: (path: string, mode: Open_Mode) -> *void, Fs_Failure {
    name := wide(path);

    if !name return null, invalid_path(path);

    defer free(name);

    access: u32 = Windows_Api.GENERIC_READ;
    creation: u32 = Windows_Api.OPEN_EXISTING;

    if mode == {
        case .READ; access = Windows_Api.GENERIC_READ;
        case .REPLACE;
            access = Windows_Api.GENERIC_WRITE;
            creation = Windows_Api.OPEN_ALWAYS;
        case .APPEND;
            // Without the right to write anywhere but the end, a seek cannot move a write off it, as with `O_APPEND`. Reading is
            // asked for so that the handle can be locked.
            access = Windows_Api.GENERIC_READ | W_FILE_APPEND_DATA | W_FILE_WRITE_ATTRIBUTES;
            creation = Windows_Api.OPEN_ALWAYS;
        case .CREATE_NEW;
            access = Windows_Api.GENERIC_WRITE;
            creation = Windows_Api.CREATE_NEW;
        case .READ_WRITE; access = Windows_Api.GENERIC_READ | Windows_Api.GENERIC_WRITE;
    }

    sharing: u32 = Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE;
    handle := Windows_Api.CreateFileW(name, access, sharing, null, creation, Windows_Api.FILE_ATTRIBUTE_NORMAL, null);

    if handle == Windows_Api.INVALID_HANDLE_VALUE {
        failure := system_failure(path);

        // Windows refuses to open a folder as a file with a plain "access denied": say what it is.
        if failure.error == .DENIED {
            info, stat_failure := sys_stat(path, true);

            if !failed(stat_failure) && info.kind == .DIRECTORY return null, .{ .IS_A_DIRECTORY, failure.code, path };
        }

        return null, failure;
    }

    if mode == .REPLACE {
        if Windows_Api.SetEndOfFile(handle) == 0 {
            failure := system_failure(path);

            Windows_Api.CloseHandle(handle);

            return null, failure;
        }
    }

    if mode == .APPEND {
        _, moved := set_pointer(handle, 0, Windows_Api.FILE_END);

        if !moved {
            failure := system_failure(path);

            Windows_Api.CloseHandle(handle);

            return null, failure;
        }
    }

    return handle, .{};
}

sys_close :: (handle: *void, path := "") -> Fs_Failure {
    if Windows_Api.CloseHandle(handle) == 0 return system_failure(path);

    return .{};
}

sys_read :: (handle: *void, data: *void, count: s64) -> s64, Fs_Failure {
    total: s64 = 0;

    // ReadFile takes 32 bits at a time.
    while total < count {
        want := cast(u32) min(count - total, 1 << 30);
        got: u32;

        if Windows_Api.ReadFile(handle, data + total, want, *got, null) == 0 return total, system_failure("");

        if got == 0 break;

        total += got;

        if got < want break;
    }

    return total, .{};
}

sys_standard_input :: () -> *void, Fs_Failure {
    handle := Windows_Api.GetStdHandle(.STD_INPUT_HANDLE);

    if !handle || handle == Windows_Api.INVALID_HANDLE_VALUE return null, .{ .NOT_FOUND, 0, "" };

    return handle, .{};
}

// A console is read as UTF-16, whatever code page it uses; a pipe or a file gives its bytes unchanged.
sys_read_standard_input :: (data: *void, count: s64) -> s64, Fs_Failure {
    handle, failure := sys_standard_input();

    if failed(failure) return 0, failure;

    mode: u32;

    if Windows_Api.GetConsoleMode(handle, *mode) != 0 return read_console(handle, data, count);

    got: u32;

    if Windows_Api.ReadFile(handle, data, cast(u32) min(count, 1 << 30), *got, null) == 0 {
        // The writer of a pipe closed it: that is its end.
        if Windows_Api.GetLastError() == W_BROKEN_PIPE return 0, .{};

        return 0, system_failure("");
    }

    return got, .{};
}

// What a console gave that the caller had no room for, as UTF-8, and the half of a surrogate pair still waiting for the
// other. Every standard input stream shares them, as they share the console.
CONSOLE_UNITS :: 256;

console_bytes: [CONSOLE_UNITS * 3 + 3] u8;
console_start: s64;
console_end: s64;
console_high: u16;
console_in_line: bool;

read_console :: (handle: HANDLE, data: *void, count: s64) -> s64, Fs_Failure {
    while console_start == console_end {
        units: [CONSOLE_UNITS + 1] u16 = ---;
        held := 0;

        if console_high {
            units[0] = console_high;
            held = 1;
        }

        got: u32;

        if Windows_Api.ReadConsoleW(handle, units.data + held, CONSOLE_UNITS, *got, null) == 0 return 0, system_failure("");
        if got == 0 return 0, .{};

        // Ctrl+Z at the start of a line is the console's end of input.
        if !console_in_line && units[held] == 0x1A return 0, .{};

        total := held + cast(s64) got;

        console_in_line = units[total - 1] != #char "\n";
        console_high = 0;

        if units[total - 1] >= 0xD800 && units[total - 1] <= 0xDBFF {
            console_high = units[total - 1];
            total -= 1;
        }

        if total == 0 continue;

        bytes := Windows_Api.WideCharToMultiByte(65001, 0, units.data, cast(s32) total, console_bytes.data, console_bytes.count, null, null);

        if bytes <= 0 return 0, system_failure("");

        console_start = 0;
        console_end = bytes;
    }

    give := min(count, console_end - console_start);

    memcpy(data, console_bytes.data + console_start, give);
    console_start += give;

    return give, .{};
}

sys_write :: (handle: *void, data: *void, count: s64) -> Fs_Failure {
    total: s64 = 0;

    while total < count {
        want := cast(u32) min(count - total, 1 << 30);
        put: u32;

        if Windows_Api.WriteFile(handle, data + total, want, *put, null) == 0 return system_failure("");

        if put == 0 return .{ .OTHER, 0, "" };

        total += put;
    }

    return .{};
}

sys_seek :: (handle: *void, offset: s64, from: Seek_From) -> s64, Fs_Failure {
    method: u32 = Windows_Api.FILE_BEGIN;

    if from == .CURRENT method = Windows_Api.FILE_CURRENT;
    if from == .END method = Windows_Api.FILE_END;

    position, moved := set_pointer(handle, offset, method);

    if !moved return -1, system_failure("");

    return position, .{};
}

set_pointer :: (handle: *void, offset: s64, method: u32) -> s64, bool {
    distance: Windows_Api.LARGE_INTEGER;
    result: Windows_Api.LARGE_INTEGER;

    distance.QuadPart = offset;

    moved := Windows_Api.SetFilePointerEx(handle, distance, *result, cast(Windows_Api.SET_FILE_POINTER_MOVE_METHOD) method) != 0;

    return result.QuadPart, moved;
}

// Handles are not buffered here, so there is nothing to hand over.
sys_flush :: (handle: *void) -> Fs_Failure {
    return .{};
}

sys_sync :: (handle: *void) -> Fs_Failure {
    if Windows_Api.FlushFileBuffers(handle) == 0 return system_failure("");

    return .{};
}

// Sets the length and puts the position back where it was.
sys_truncate :: (handle: *void, length: s64) -> Fs_Failure {
    position, failure := sys_seek(handle, 0, .CURRENT);

    if failed(failure) return failure;

    _, failure = sys_seek(handle, length, .START);

    if failed(failure) return failure;

    cut := Windows_Api.SetEndOfFile(handle) != 0;
    problem := ifx cut then Fs_Failure.{} else system_failure("");

    _, failure = sys_seek(handle, position, .START);

    if failed(problem) return problem;

    return failure;
}

// 100-nanosecond ticks since 1601 to nanoseconds since 1970.
unix_nanoseconds :: (time: Windows_Api.FILETIME) -> s64 {
    ticks := ((cast(s64) time.dwHighDateTime) << 32) | cast(s64) time.dwLowDateTime;

    return (ticks - 116444736000000000) * 100;
}

sys_stat :: (path: string, follow: bool) -> Info, Fs_Failure {
    name := wide(path);

    if !name return .{}, invalid_path(path);

    defer free(name);

    data: Windows_Api.WIN32_FILE_ATTRIBUTE_DATA;

    if Windows_Api.GetFileAttributesExW(name, .GetFileExInfoStandard, *data) == 0 return .{}, system_failure(path);

    // The attributes above are the link's own: what it points at, if anything, says what to report.
    if follow && (data.dwFileAttributes & Windows_Api.FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
        sharing: u32 = Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE;
        handle := Windows_Api.CreateFileW(name, Windows_Api.FILE_READ_ATTRIBUTES, sharing, null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null);

        if handle == Windows_Api.INVALID_HANDLE_VALUE return .{}, system_failure(path);

        defer Windows_Api.CloseHandle(handle);

        target: Windows_Api.BY_HANDLE_FILE_INFORMATION;

        if Windows_Api.GetFileInformationByHandle(handle, *target) == 0 return .{}, system_failure(path);

        data.dwFileAttributes = target.dwFileAttributes;
        data.ftLastWriteTime = target.ftLastWriteTime;
        data.nFileSizeHigh = target.nFileSizeHigh;
        data.nFileSizeLow = target.nFileSizeLow;
    }

    info: Info;

    info.kind = .FILE;
    info.size = ((cast(s64) data.nFileSizeHigh) << 32) | cast(s64) data.nFileSizeLow;
    info.modified_ns = unix_nanoseconds(data.ftLastWriteTime);

    if data.dwFileAttributes & Windows_Api.FILE_ATTRIBUTE_DIRECTORY info.kind = .DIRECTORY;

    if info.kind == .DIRECTORY {
        info.permissions = 0x1FF;
    } else if data.dwFileAttributes & Windows_Api.FILE_ATTRIBUTE_READONLY {
        info.permissions = 0x124;
    } else {
        info.permissions = 0x1B6;
    }

    // A reparse point is a link (or a mount point); the attributes alone do not follow it.
    if data.dwFileAttributes & Windows_Api.FILE_ATTRIBUTE_REPARSE_POINT {
        if !follow {
            info.kind = .LINK;
        }
    }

    return info, .{};
}

sys_make_dir :: (path: string) -> Fs_Failure {
    name := wide(path);

    if !name return invalid_path(path);

    defer free(name);

    if Windows_Api.CreateDirectoryW(name, null) == 0 return system_failure(path);

    return .{};
}

sys_make_private_dir :: (path: string) -> Fs_Failure {
    return sys_make_dir(path);
}

sys_remove_file :: (path: string) -> Fs_Failure {
    name := wide(path);

    if !name return invalid_path(path);

    defer free(name);

    // A link to a folder goes the way a folder does: `DeleteFileW` refuses it.
    attributes := Windows_Api.GetFileAttributesW(name);
    folder_link := attributes != Windows_Api.INVALID_FILE_ATTRIBUTES && (attributes & Windows_Api.FILE_ATTRIBUTE_DIRECTORY) != 0 && (attributes & Windows_Api.FILE_ATTRIBUTE_REPARSE_POINT) != 0;

    if folder_link {
        if Windows_Api.RemoveDirectoryW(name) == 0 return system_failure(path);

        return .{};
    }

    if Windows_Api.DeleteFileW(name) == 0 return system_failure(path);

    return .{};
}

sys_remove_dir :: (path: string) -> Fs_Failure {
    name := wide(path);

    if !name return invalid_path(path);

    defer free(name);

    if Windows_Api.RemoveDirectoryW(name) == 0 return system_failure(path);

    return .{};
}

// Moves over an existing file in one step and writes the move through to the device.
sys_rename :: (from: string, to: string) -> Fs_Failure {
    wide_from := wide(from);

    if !wide_from return invalid_path(from);

    defer free(wide_from);

    wide_to := wide(to);

    if !wide_to return invalid_path(to);

    defer free(wide_to);

    flags: u32 = Windows_Api.MOVEFILE_REPLACE_EXISTING | Windows_Api.MOVEFILE_WRITE_THROUGH;

    if Windows_Api.MoveFileExW(wide_from, wide_to, flags) == 0 return system_failure(from);

    return .{};
}

sys_list_names :: (path: string, names: *[..] string) -> Fs_Failure {
    pattern := wide(tprint("%/*", path));

    if !pattern return invalid_path(path);

    defer free(pattern);

    found: Windows_Api.WIN32_FIND_DATAW;
    search := Windows_Api.FindFirstFileW(pattern, *found);

    if search == Windows_Api.INVALID_HANDLE_VALUE return system_failure(path);

    defer Windows_Api.FindClose(search);

    while true {
        name, ok := Text.from_utf16(found.cFileName.data);

        if ok {
            if name == "." || name == ".." free(name);
            else array_add(names, name);
        }

        if Windows_Api.FindNextFileW(search, *found) == 0 break;
    }

    return .{};
}

sys_working_directory :: () -> string, Fs_Failure {
    needed := Windows_Api.GetCurrentDirectoryW(0, null);

    if needed == 0 return "", system_failure("");

    buffer := cast(*u16) alloc(cast(s64) needed * 2);

    defer free(buffer);

    count := Windows_Api.GetCurrentDirectoryW(needed, buffer);

    if count == 0 || count >= needed return "", system_failure("");

    text, ok := Text.utf8_text(buffer, cast(s64) count);

    if !ok return "", .{ .INVALID, 0, "" };

    // Paths in this module use `/`.
    for *text if it.* == #char "\\" it.* = #char "/";

    return text, .{};
}

// Creates a new file that did not exist, open for reading and writing. A file made here is private to the user through
// the default permissions of the folder; there are no owner bits to set.
sys_create_exclusive :: (path: string, private: bool) -> *void, Fs_Failure {
    name := wide(path);

    if !name return null, invalid_path(path);

    defer free(name);

    access: u32 = Windows_Api.GENERIC_READ | Windows_Api.GENERIC_WRITE;
    sharing: u32 = Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE;
    handle := Windows_Api.CreateFileW(name, access, sharing, null, Windows_Api.CREATE_NEW, Windows_Api.FILE_ATTRIBUTE_NORMAL, null);

    if handle == Windows_Api.INVALID_HANDLE_VALUE return null, system_failure(path);

    return handle, .{};
}

// Folders cannot be opened like files here, and renames are written through already: only check the folder is there.
sys_sync_dir :: (path: string) -> Fs_Failure {
    info, failure := sys_stat(path, true);

    if failed(failure) return failure;
    if info.kind != .DIRECTORY return .{ .NOT_A_DIRECTORY, 0, path };

    return .{};
}

sys_disk_space :: (path: string) -> Space, Fs_Failure {
    name := wide(path);

    if !name return .{}, invalid_path(path);

    defer free(name);

    available, total, free_bytes: Windows_Api.ULARGE_INTEGER;

    // The call takes a folder; a file is asked about through the folder that holds it.
    info, stat_failure := sys_stat(path, true);

    if !failed(stat_failure) && info.kind != .DIRECTORY {
        holder := parent(path);
        folder := wide(ifx holder.count then holder else ".");

        if !folder return .{}, invalid_path(path);

        defer free(folder);

        if Windows_Api.GetDiskFreeSpaceExW(folder, *available, *total, *free_bytes) == 0 return .{}, system_failure(path);
    } else if Windows_Api.GetDiskFreeSpaceExW(name, *available, *total, *free_bytes) == 0 return .{}, system_failure(path);

    space: Space;
    space.total = ((cast(u64) total.HighPart) << 32) | cast(u64) total.LowPart;
    space.free = ((cast(u64) free_bytes.HighPart) << 32) | cast(u64) free_bytes.LowPart;
    space.available = ((cast(u64) available.HighPart) << 32) | cast(u64) available.LowPart;

    return space, .{};
}

// Locks the whole file. A byte-range lock on a Windows file is mandatory: other handles cannot read or write the range
// either. With `wait` false, a lock held elsewhere gives `false` and no failure.
sys_lock :: (handle: *void, mode: Lock_Mode, wait: bool) -> bool, Fs_Failure {
    flags: u32;

    if mode == .EXCLUSIVE flags |= Windows_Api.LOCKFILE_EXCLUSIVE_LOCK;
    if !wait flags |= Windows_Api.LOCKFILE_FAIL_IMMEDIATELY;

    area: Windows_Api.OVERLAPPED;

    if Windows_Api.LockFileEx(handle, flags, 0, 0xFFFFFFFF, 0xFFFFFFFF, *area) != 0 return true, .{};

    code := cast(s32) Windows_Api.GetLastError();

    if !wait && code == Windows_Api_Errors.ERROR_LOCK_VIOLATION return false, .{};

    return false, .{ classify(code), code, "" };
}

sys_unlock :: (handle: *void) -> Fs_Failure {
    area: Windows_Api.OVERLAPPED;

    if Windows_Api.UnlockFileEx(handle, 0, 0xFFFFFFFF, 0xFFFFFFFF, *area) == 0 return system_failure("");

    return .{};
}

sys_map :: (stream: *Stream, length: s64, writable: bool) -> Mapping, Fs_Failure {
    protection: u32 = Windows_Api.PAGE_READONLY;
    view: u32 = Windows_Api.FILE_MAP_READ;

    if writable {
        protection = Windows_Api.PAGE_READWRITE;
        view = Windows_Api.FILE_MAP_WRITE;
    }

    object := Windows_Api.CreateFileMappingW(stream.handle, null, protection, 0, 0, null);

    if !object return .{}, system_failure("");

    // The view keeps the mapping object alive, so the object's own handle is closed at once.
    base := Windows_Api.MapViewOfFile(object, view, 0, 0, cast(u64) length);
    failure := ifx base then Fs_Failure.{} else system_failure("");

    Windows_Api.CloseHandle(object);

    if !base return .{}, failure;

    mapping: Mapping;
    mapping.base = base;
    mapping.length = length;
    mapping.writable = writable;
    mapping.data.data = base;
    mapping.data.count = length;

    return mapping, .{};
}

sys_unmap :: (mapping: *Mapping) -> Fs_Failure {
    if Windows_Api.UnmapViewOfFile(mapping.base) == 0 return system_failure("");

    return .{};
}

sys_map_flush :: (mapping: *Mapping) -> Fs_Failure {
    if Windows_Api.FlushViewOfFile(mapping.base, cast(u64) mapping.length) == 0 return system_failure("");

    return .{};
}

// Only the owner's write bit means anything here: without it the file is marked read-only.
sys_set_permissions :: (path: string, permissions: u32) -> Fs_Failure {
    name := wide(path);

    if !name return invalid_path(path);

    defer free(name);

    attributes := Windows_Api.GetFileAttributesW(name);

    if attributes == Windows_Api.INVALID_FILE_ATTRIBUTES return system_failure(path);

    if permissions & 0x80 attributes &= ~Windows_Api.FILE_ATTRIBUTE_READONLY;
    else attributes |= Windows_Api.FILE_ATTRIBUTE_READONLY;

    if Windows_Api.SetFileAttributesW(name, attributes) == 0 return system_failure(path);

    return .{};
}

sys_set_modified :: (path: string, modified_ns: s64) -> Fs_Failure {
    name := wide(path);

    if !name return invalid_path(path);

    defer free(name);

    sharing: u32 = Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE;
    handle := Windows_Api.CreateFileW(name, Windows_Api.FILE_WRITE_ATTRIBUTES, sharing, null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null);

    if handle == Windows_Api.INVALID_HANDLE_VALUE return system_failure(path);

    ticks := modified_ns / 100 + 116444736000000000;
    time: Windows_Api.FILETIME;

    time.dwLowDateTime = cast(u32) (ticks & 0xFFFFFFFF);
    time.dwHighDateTime = cast(u32) (ticks >> 32);

    failure: Fs_Failure;

    if Windows_Api.SetFileTime(handle, null, null, *time) == 0 failure = system_failure(path);

    Windows_Api.CloseHandle(handle);

    return failure;
}

// Which file a path names: the volume and the number on it. Two paths with the same pair are one file.
sys_identity :: (path: string) -> device: u64, number: u64, Fs_Failure {
    name := wide(path);

    if !name return 0, 0, invalid_path(path);

    defer free(name);

    sharing: u32 = Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE;
    handle := Windows_Api.CreateFileW(name, Windows_Api.FILE_READ_ATTRIBUTES, sharing, null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null);

    if handle == Windows_Api.INVALID_HANDLE_VALUE return 0, 0, system_failure(path);

    defer Windows_Api.CloseHandle(handle);

    data: Windows_Api.BY_HANDLE_FILE_INFORMATION;

    if Windows_Api.GetFileInformationByHandle(handle, *data) == 0 return 0, 0, system_failure(path);

    return cast(u64) data.dwVolumeSerialNumber, ((cast(u64) data.nFileIndexHigh) << 32) | cast(u64) data.nFileIndexLow, .{};
}

sys_make_hard_link :: (existing: string, path: string) -> Fs_Failure {
    old := wide(existing);

    if !old return invalid_path(existing);

    defer free(old);

    name := wide(path);

    if !name return invalid_path(path);

    defer free(name);

    if Windows_Api.CreateHardLinkW(name, old, null) == 0 return system_failure(path);

    return .{};
}

// A link to a folder needs its own flag, so the target is looked up first (relative to the link's folder).
sys_make_link :: (path: string, target: string) -> Fs_Failure {
    flags: u32 = Windows_Api.SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE;

    place := target;

    if !is_absolute(target) place = join(parent(path), target);

    info, failure := sys_stat(place, true);

    if !failed(failure) && info.kind == .DIRECTORY flags |= Windows_Api.SYMBOLIC_LINK_FLAG_DIRECTORY;

    // The system wants backslashes in the text of a relative link.
    text := copy_string(target);

    defer free(text);

    for *text {
        if it.* == #char "/" it.* = #char "\\";
    }

    name := wide(path);

    if !name return invalid_path(path);

    defer free(name);

    // The link's text is stored as written: a relative one stays relative.
    destination := ifx text.count then Text.to_utf16(text) else null;

    if !destination return invalid_path(target);

    defer free(destination);

    if Windows_Api.CreateSymbolicLinkW(name, destination, flags) == 0 return system_failure(path);

    return .{};
}

// The path a link's text names. A relative one is read from the folder the link is really in, and `..` is taken out of
// a path before Windows follows the links in it, so that folder is asked for first.
sys_link_destination :: (link: string, target: string) -> string {
    folder := parent(link);

    if !folder.count folder = ".";

    real, found := final_path(folder);

    if found folder = real;

    // `\x` is on the drive of the link.
    rooted := target.count > 0 && target[0] == #char "/" && !(target.count > 1 && target[1] == #char "/");

    if rooted && folder.count > 1 && folder[1] == #char ":" return tprint("%1%2", string.{ 2, folder.data }, target);

    return join(folder, target);
}

// The path of the folder `path` with every link followed, in temporary storage.
final_path :: (path: string) -> string, bool {
    name := wide(path);

    if !name return "", false;

    defer free(name);

    sharing: u32 = Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE;
    handle := Windows_Api.CreateFileW(name, Windows_Api.FILE_READ_ATTRIBUTES, sharing, null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null);

    if handle == Windows_Api.INVALID_HANDLE_VALUE return "", false;

    defer Windows_Api.CloseHandle(handle);

    // The longest path Windows has, in UTF-16.
    capacity: u32 = 32768;
    buffer := cast(*u16) alloc(capacity * 2,, temp);
    length := Windows_Api.GetFinalPathNameByHandleW(handle, buffer, capacity, .VOLUME_NAME_DOS);

    if !length || length >= capacity return "", false;

    text, converted := Text.utf8_text(buffer, length,, temp);

    if !converted return "", false;

    for *text {
        if it.* == #char "\\" it.* = #char "/";
    }

    // `//?/C:/x` is `C:/x`, and `//?/UNC/host/x` is `//host/x`.
    if text.count > 8 && string.{ 8, text.data } == "//?/UNC/" return tprint("//%", string.{ text.count - 8, text.data + 8 }), true;
    if text.count > 4 && string.{ 4, text.data } == "//?/" return string.{ text.count - 4, text.data + 4 }, true;

    return text, true;
}

// The text of a link, from `context.allocator`: the print name in the reparse data (`/` for `\`).
sys_read_link :: (path: string) -> string, Fs_Failure {
    name := wide(path);

    if !name return "", invalid_path(path);

    defer free(name);

    sharing: u32 = Windows_Api.FILE_SHARE_READ | Windows_Api.FILE_SHARE_WRITE | Windows_Api.FILE_SHARE_DELETE;
    handle := Windows_Api.CreateFileW(name, Windows_Api.FILE_READ_ATTRIBUTES, sharing, null, Windows_Api.OPEN_EXISTING, Windows_Api.FILE_FLAG_OPEN_REPARSE_POINT | Windows_Api.FILE_FLAG_BACKUP_SEMANTICS, null);

    if handle == Windows_Api.INVALID_HANDLE_VALUE return "", system_failure(path);

    defer Windows_Api.CloseHandle(handle);

    buffer := cast(*u8) alloc(Windows_Api.MAXIMUM_REPARSE_DATA_BUFFER_SIZE);

    defer free(buffer);

    returned: u32;

    if Windows_Api.DeviceIoControl(handle, Windows_Api.FSCTL_GET_REPARSE_POINT, null, 0, buffer, Windows_Api.MAXIMUM_REPARSE_DATA_BUFFER_SIZE, *returned, null) == 0 {
        // A path that is not a reparse point at all is not a link.
        code := cast(s32) Windows_Api.GetLastError();

        if code == 4390 return "", .{ .INVALID, code, path };

        return "", system_failure(path);
    }

    // ULONG tag, USHORT data length, USHORT reserved; then for a symbolic link four USHORTs (substitute name offset and
    // length, print name offset and length), a ULONG of flags, and the names as UTF-16.
    if (cast(*u32) buffer).* != Windows_Api.IO_REPARSE_TAG_SYMLINK return "", .{ .INVALID, 0, path };

    print_offset := cast(s64) (cast(*u16) (buffer + 12)).*;
    print_length := cast(s64) (cast(*u16) (buffer + 14)).*;
    names := buffer + 20;

    text, converted := Text.utf8_text(cast(*u16) (names + print_offset), print_length / 2);

    if !converted return "", .{ .INVALID, 0, path };

    for *text {
        if it.* == #char "\\" it.* = #char "/";
    }

    return text, .{};
}
