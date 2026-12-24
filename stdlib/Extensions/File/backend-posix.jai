// The Unix and WASI side: the C library's streams and file calls. Only this file and `backend-windows.jai` know the
// system; everything else in the module is written against the procedures here.

#scope_module

Streams :: #import "internal/files/open-stream";

#if OS == .WASM {
    P :: #import "internal/files/wasi-libc";

    size_t :: P.size_t;
} else {
    P :: #import "internal/bindings/posix/files";
    Memory :: #import "internal/bindings/posix/memory";
    Types :: #import "internal/bindings/posix/types";

    size_t :: Types.size_t;

    Errno :: #import "internal/bindings/posix/errno";
    // `statvfs`: the C library's file system calls live in this part, apart from the stream calls above.
    Volume :: #import "internal/bindings/posix/system";
}

#if OS == .WASM {
    E_PERM :: 1;
    E_NOENT :: 2;
    E_ACCES :: 13;
    E_EXIST :: 17;
    E_XDEV :: 18;
    E_NOTDIR :: 20;
    E_ISDIR :: 21;
    E_INVAL :: 22;
    E_NAMETOOLONG :: 36;
    E_NOTEMPTY :: 39;
    E_LOOP :: 40;
} else {
    E_PERM :: Errno.EPERM;
    E_NOENT :: Errno.ENOENT;
    E_ACCES :: Errno.EACCES;
    E_EXIST :: Errno.EEXIST;
    E_XDEV :: Errno.EXDEV;
    E_NOTDIR :: Errno.ENOTDIR;
    E_ISDIR :: Errno.EISDIR;
    E_INVAL :: Errno.EINVAL;
    E_NAMETOOLONG :: Errno.ENAMETOOLONG;
    E_NOTEMPTY :: Errno.ENOTEMPTY;
    E_LOOP :: Errno.ELOOP;
}

system_code :: () -> s32 {
    #if OS == .WASM return cast(s32) P.errno();
    else return cast(s32) Errno.errno();
}

classify :: (code: s32) -> Fs_Error {
    if code == {
        case E_NOENT; return .NOT_FOUND;
        case E_EXIST; return .EXISTS;
        case E_ACCES; return .DENIED;
        case E_PERM; return .DENIED;
        case E_NOTEMPTY; return .NOT_EMPTY;
        case E_NOTDIR; return .NOT_A_DIRECTORY;
        case E_ISDIR; return .IS_A_DIRECTORY;
        case E_LOOP; return .LOOP;
        case E_XDEV; return .CROSS_DEVICE;
        case E_NAMETOOLONG; return .TOO_LONG;
        case E_INVAL; return .INVALID;
    }

    return .OTHER;
}

// The failure of the last call, from `errno`.
system_failure :: (path: string) -> Fs_Failure {
    code := system_code();

    return .{ classify(code), code, path };
}

c_path :: (path: string) -> *u8 {
    return temp_c_string(path);
}

sys_open :: (path: string, mode: Open_Mode) -> *void, Fs_Failure {
    flags := "rb";

    if mode == {
        case .READ; flags = "rb";
        case .REPLACE; flags = "wb";
        case .APPEND; flags = "ab";
        case .CREATE_NEW; flags = "wbx";
        case .READ_WRITE; flags = "r+b";
    }

    handle := Streams.open_stream(c_path(path), flags.data);

    if !handle return null, system_failure(path);

    return handle, .{};
}

sys_close :: (handle: *void, path := "") -> Fs_Failure {
    if P.fclose(cast(*P.FILE) handle) != 0 return system_failure(path);

    return .{};
}

// The most bytes one `fread` or `fwrite` is given: a `size_t` is 32 bits wide on 32-bit targets, and a longer
// transfer goes in several calls.
TRANSFER_LIMIT :: 1 << 30;

sys_read :: (handle: *void, data: *void, count: s64) -> s64, Fs_Failure {
    file := cast(*P.FILE) handle;
    done: s64;

    while done < count {
        want := min(count - done, TRANSFER_LIMIT);
        got := cast(s64) P.fread(data + done, 1, cast(size_t) want, file);

        done += got;

        if got < want break;
    }

    if done < count && P.ferror(file) != 0 return done, system_failure("");

    return done, .{};
}

sys_write :: (handle: *void, data: *void, count: s64) -> Fs_Failure {
    done: s64;

    while done < count {
        want := min(count - done, TRANSFER_LIMIT);

        if cast(s64) P.fwrite(data + done, 1, cast(size_t) want, cast(*P.FILE) handle) != want return system_failure("");

        done += want;
    }

    return .{};
}

// Standard input has no `FILE` here: the C library would read ahead into its own buffer.
sys_standard_input :: () -> *void, Fs_Failure {
    #if OS == .WASM {
        return null, .{ .UNSUPPORTED, 0, "" };
    } else {
        // `read` needs no handle; `Stream` needs one that is not null.
        return cast(*void) 1, .{};
    }
}

sys_read_standard_input :: (data: *void, count: s64) -> s64, Fs_Failure {
    #if OS == .WASM {
        return 0, .{ .UNSUPPORTED, 0, "" };
    } else {
        while true {
            got := cast(s64) P.read(0, data, xx min(count, TRANSFER_LIMIT));

            if got >= 0 return got, .{};
            if Errno.errno() != Errno.EINTR return 0, system_failure("");
        }

        return 0, .{};
    }
}

sys_seek :: (handle: *void, offset: s64, from: Seek_From) -> s64, Fs_Failure {
    file := cast(*P.FILE) handle;
    whence: s32 = 0;

    if from == .CURRENT whence = 1;
    if from == .END whence = 2;

    if P.fseeko(file, offset, whence) != 0 return -1, system_failure("");

    position := P.ftello(file);

    if position < 0 return -1, system_failure("");

    return position, .{};
}

sys_flush :: (handle: *void) -> Fs_Failure {
    if P.fflush(cast(*P.FILE) handle) != 0 return system_failure("");

    return .{};
}

sys_sync :: (handle: *void) -> Fs_Failure {
    file := cast(*P.FILE) handle;

    if P.fflush(file) != 0 return system_failure("");

    descriptor := P.fileno(file);

    if descriptor < 0 || P.fsync(descriptor) != 0 return system_failure("");

    return .{};
}

sys_truncate :: (handle: *void, length: s64) -> Fs_Failure {
    file := cast(*P.FILE) handle;

    if P.fflush(file) != 0 return system_failure("");

    descriptor := P.fileno(file);

    if descriptor < 0 || P.ftruncate(descriptor, length) != 0 return system_failure("");

    return .{};
}

sys_stat :: (path: string, follow: bool) -> Info, Fs_Failure {
    status: P.stat_t;
    result: s64;

    if follow result = cast(s64) P.stat(c_path(path), *status);
    else result = cast(s64) P.lstat(c_path(path), *status);

    if result != 0 return .{}, system_failure(path);

    info: Info;
    format := status.st_mode & 0xF000;

    info.kind = .OTHER;

    if format == 0x8000 info.kind = .FILE;
    if format == 0x4000 info.kind = .DIRECTORY;
    if format == 0xA000 info.kind = .LINK;

    info.permissions = cast(u32) status.st_mode & 0xFFF;
    info.size = cast(s64) status.st_size;
    info.modified_ns = cast(s64) status.st_mtime.tv_sec * 1000000000 + cast(s64) status.st_mtime.tv_nsec;

    return info, .{};
}

sys_make_dir :: (path: string) -> Fs_Failure {
    if P.mkdir(c_path(path), cast(P.mode_t) 0x1FF) != 0 return system_failure(path);

    return .{};
}

sys_make_private_dir :: (path: string) -> Fs_Failure {
    if P.mkdir(c_path(path), cast(P.mode_t) 0x1C0) != 0 return system_failure(path);

    return .{};
}

sys_remove_file :: (path: string) -> Fs_Failure {
    if P.unlink(c_path(path)) != 0 return system_failure(path);

    return .{};
}

sys_remove_dir :: (path: string) -> Fs_Failure {
    if P.rmdir(c_path(path)) != 0 return system_failure(path);

    return .{};
}

// Renames over an existing file: the call is one step of the file system.
sys_rename :: (from: string, to: string) -> Fs_Failure {
    if P.rename(c_path(from), c_path(to)) != 0 return system_failure(from);

    return .{};
}

// Adds the names in folder `path`, without `.` and `..`, to `names`. Each name is a copy from `context.allocator`.
sys_list_names :: (path: string, names: *[..] string) -> Fs_Failure {
    directory := P.opendir(c_path(path));

    if !directory return system_failure(path);

    defer P.closedir(directory);

    while true {
        entry := P.readdir(directory);

        if !entry break;

        name := to_string(cast(*u8) entry.d_name.data);

        if name == "." || name == ".." continue;

        array_add(names, copy_string(name));
    }

    return .{};
}

sys_working_directory :: () -> string, Fs_Failure {
    size: s64 = 256;

    while size <= 1 << 20 {
        buffer := cast(*u8) alloc(size);

        defer free(buffer);

        if P.getcwd(buffer, cast(size_t) size) {
            return copy_string(to_string(buffer)), .{};
        }

        if system_code() != E_RANGE return "", system_failure("");

        size *= 2;
    }

    return "", .{ .TOO_LONG, 0, "" };
}

#if OS == .WASM {
    E_RANGE :: 34;
} else {
    E_RANGE :: Errno.ERANGE;
}

sys_temp_root :: () -> string {
    return "/tmp";
}

// Creates a new file that did not exist, open for reading and writing. `private` gives it owner-only permissions where
// the system has owners; otherwise the usual defaults of the process apply.
sys_create_exclusive :: (path: string, private: bool) -> *void, Fs_Failure {
    #if OS == .WASM {
        handle := P.fopen(c_path(path), c_path("w+bx"));

        if !handle return null, system_failure(path);

        return handle, .{};
    } else {
        descriptor := P.open(c_path(path), P.O_RDWR | P.O_CREAT | P.O_EXCL | P.O_CLOEXEC, cast(u32) ifx private then 0x180 else 0x1B6);

        if descriptor < 0 return null, system_failure(path);

        handle := P.fdopen(descriptor, c_path("w+b"));

        if !handle {
            failure := system_failure(path);

            P.close(descriptor);

            return null, failure;
        }

        return handle, .{};
    }
}

sys_sync_dir :: (path: string) -> Fs_Failure {
    folder := Streams.open_stream(c_path(path), "rb".data);

    if !folder return system_failure(path);

    failure := sys_sync(folder);

    P.fclose(folder);

    if failed(failure) failure.path = path;

    return failure;
}

#if OS != .WASM {
    sys_set_modified :: (path: string, modified_ns: s64) -> Fs_Failure {
        seconds := modified_ns / 1000000000;
        nanos := modified_ns % 1000000000;

        if nanos < 0 {
            nanos += 1000000000;
            seconds -= 1;
        }

        times: [2] P.timespec;

        // The access time is left as it is.
        times[0].tv_nsec = P.UTIME_OMIT;
        times[1].tv_sec = xx seconds;
        times[1].tv_nsec = xx nanos;

        // Android's declaration takes a pointer to the first of the two; the others take the array.
        #if OS == .ANDROID result := P.utimensat(P.AT_FDCWD, c_path(path), times.data, 0);
        else result := P.utimensat(P.AT_FDCWD, c_path(path), *times, 0);

        if result != 0 return system_failure(path);

        return .{};
    }

    sys_set_permissions :: (path: string, permissions: u32) -> Fs_Failure {
        if P.chmod(c_path(path), cast(P.mode_t) (permissions & 0xFFF)) != 0 return system_failure(path);

        return .{};
    }

    sys_disk_space :: (path: string) -> Space, Fs_Failure {
        status: Volume.statvfs;

        if Volume.statvfs_(c_path(path), *status) != 0 return .{}, system_failure(path);

        // The counts are in fragments; a volume that reports none counts in blocks.
        unit := cast(u64) status.f_frsize;

        if unit == 0 unit = cast(u64) status.f_bsize;

        space: Space;
        space.total = cast(u64) status.f_blocks * unit;
        space.free = cast(u64) status.f_bfree * unit;
        space.available = cast(u64) status.f_bavail * unit;

        return space, .{};
    }

    // Takes the advisory lock of the file `handle` is open on. With `wait` false, a lock held elsewhere gives `false`
    // and no failure.
    sys_lock :: (handle: *void, mode: Lock_Mode, wait: bool) -> bool, Fs_Failure {
        descriptor := P.fileno(cast(*P.FILE) handle);

        if descriptor < 0 return false, system_failure("");

        operation: s32 = cast(s32) ifx mode == .SHARED then P.LOCK_SH else P.LOCK_EX;

        if !wait operation |= P.LOCK_NB;

        while true {
            if P.flock_(descriptor, operation) == 0 return true, .{};

            code := system_code();

            if code == Errno.EINTR continue;
            if !wait && code == Errno.EWOULDBLOCK return false, .{};

            return false, system_failure("");
        }

        return false, .{};
    }

    sys_unlock :: (handle: *void) -> Fs_Failure {
        descriptor := P.fileno(cast(*P.FILE) handle);

        if descriptor < 0 return system_failure("");

        if P.flock_(descriptor, P.LOCK_UN) != 0 return system_failure("");

        return .{};
    }

    sys_make_link :: (path: string, target: string) -> Fs_Failure {
        if P.symlink(c_path(target), c_path(path)) != 0 return system_failure(path);

        return .{};
    }

    sys_make_hard_link :: (existing: string, path: string) -> Fs_Failure {
        if P.link(c_path(existing), c_path(path)) != 0 return system_failure(path);

        return .{};
    }

    // The text of a link, from `context.allocator`.
    sys_read_link :: (path: string) -> string, Fs_Failure {
        capacity: s64 = 256;

        while true {
            buffer := cast(*u8) alloc(capacity);
            count := cast(s64) P.readlink(c_path(path), buffer, cast(size_t) capacity);

            if count < 0 {
                failure := system_failure(path);

                free(buffer);

                return "", failure;
            }

            // A full buffer may have cut the text: ask again with room to spare.
            if count < capacity return string.{ count, buffer }, .{};

            free(buffer);
            capacity *= 2;
        }

        return "", .{};
    }

    // The path a link's text names: a relative one is read from the folder of the link, which the system finds.
    sys_link_destination :: (link: string, target: string) -> string {
        return join(parent(link), target);
    }

    // Which file a path names: the device and the number on it. Two paths with the same pair are one file.
    sys_identity :: (path: string) -> device: u64, number: u64, Fs_Failure {
        status: P.stat_t;

        if P.stat(c_path(path), *status) != 0 return 0, 0, system_failure(path);

        return cast(u64) status.st_dev, cast(u64) status.st_ino, .{};
    }
}

#if OS == .WASM {
    sys_map :: (stream: *Stream, length: s64, writable: bool) -> Mapping, Fs_Failure {
        return .{}, .{ .UNSUPPORTED, 0, "" };
    }

    sys_unmap :: (mapping: *Mapping) -> Fs_Failure {
        return .{ .UNSUPPORTED, 0, "" };
    }

    sys_map_flush :: (mapping: *Mapping) -> Fs_Failure {
        return .{ .UNSUPPORTED, 0, "" };
    }
} else {
    sys_map :: (stream: *Stream, length: s64, writable: bool) -> Mapping, Fs_Failure {
        descriptor := P.fileno(cast(*P.FILE) stream.handle);

        if descriptor < 0 return .{}, system_failure("");

        // A length past what a `size_t` counts cannot be mapped.
        if size_of(size_t) == 4 && length > 0xFFFF_FFFF return .{}, .{ .TOO_LARGE, 0, "" };

        protection: s32 = Memory.PROT_READ;

        if writable protection |= Memory.PROT_WRITE;

        base := Memory.mmap(null, cast(size_t) length, protection, Memory.MAP_SHARED, descriptor, 0);

        if base == Memory.MAP_FAILED return .{}, system_failure("");

        mapping: Mapping;
        mapping.base = base;
        mapping.length = length;
        mapping.writable = writable;
        mapping.data.data = base;
        mapping.data.count = length;

        return mapping, .{};
    }

    sys_unmap :: (mapping: *Mapping) -> Fs_Failure {
        if Memory.munmap(mapping.base, cast(size_t) mapping.length) != 0 return system_failure("");

        return .{};
    }

    sys_map_flush :: (mapping: *Mapping) -> Fs_Failure {
        if Memory.msync(mapping.base, cast(size_t) mapping.length, Memory.MS_SYNC) != 0 return system_failure("");

        return .{};
    }
}
