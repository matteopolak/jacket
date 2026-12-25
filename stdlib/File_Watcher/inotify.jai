#scope_module
Inotify :: #import "internal/bindings/posix/poll";
Posix_Api_Errno :: #import "internal/bindings/posix/errno";
Posix_Api_Files :: #import "internal/bindings/posix/files";
Posix_Api_Stdlib :: #import "internal/bindings/posix/stdlib";
Posix_Api_Types :: #import "internal/bindings/posix/types";
HT :: #import "Hash_Table";
#import "Hash_Table";
U :: #import "File_Utilities";
Event_Records :: #import "internal/watching/event-records";
Strings :: #import "String";

#import "internal/libc";

Pending_Move :: struct {
    cookie: u32;
    path: string;
    deadline: float64;
}

// A watch on a folder that a pending move took away. The watch is known by its descriptor, not its path, since another
// folder can be made at that path before the move is paired or given up.
Moved_Watch :: struct {
    cookie: u32;
    descriptor: s32;
}

backend_init :: (watcher: *$T/File_Watcher, state: *State) -> bool {
    descriptor := Inotify.inotify_init1(Inotify.IN_NONBLOCK | Inotify.IN_CLOEXEC);
    if descriptor < 0 {
        report_errno("inotify_init1");
        return false;
    }

    buffer := state.owner.proc(.ALLOCATE, watcher.buffer_size, 0, null, state.owner.data);
    if !buffer {
        if Posix_Api_Files.close(descriptor) != 0 report_errno("close after inotify allocation failure");
        return false;
    }

    paths := B.New(Pool.Pool);
    if !paths {
        state.owner.proc(.FREE, 0, watcher.buffer_size, buffer, state.owner.data);
        if Posix_Api_Files.close(descriptor) != 0 report_errno("close after path pool allocation failure");
        return false;
    }

    Pool.set_allocators(paths, state.owner);
    state.descriptor = descriptor;
    state.read_buffer = buffer;
    state.read_capacity = watcher.buffer_size;
    state.path_storage = paths;
    state.moves.allocator = state.owner;
    state.moved.allocator = state.owner;
    watcher.inotify_instance = descriptor;
    watcher.inotify_data = buffer;
    watcher.path_pool = paths;
    watcher.watch_paths.allocator = state.owner;

    return true;
}

report_errno :: (operation: string) {
    message := B.sprint("File_Watcher % failed (errno %)", operation, Posix_Api_Errno.errno());
    defer B.free(message);
    report_error(message);
}

backend_add_directory :: (watcher: *$T/File_Watcher, state: *State, path: string) -> bool {
    for byte: path if byte == 0 return false;
    if !path.count return false;

    native := B.to_c_string(path);

    defer B.free(native);
    absolute := Posix_Api_Stdlib.realpath(native, null);
    if !absolute {
        report_errno("realpath");
        return false;
    }

    defer c_free(absolute);
    count: int;
    while absolute[count] != 0 count += 1;

    root: string = .{ count, absolute };
    if !register_path(watcher, state, root) return false;

    found := false;
    for existing: state.roots if existing == root found = true;

    if !found {
        stored := pooled_path(watcher.path_pool, root);
        if !stored return false;
        B.array_add(*state.roots, stored);
    }

    if !watcher.watch_recursively return true;

    return register_tree(watcher, state, root);
}

register_path :: (watcher: *$T/File_Watcher, state: *State, path: string) -> bool {
    native := B.to_c_string(path);

    defer B.free(native);
    mask: u32 = Inotify.IN_CREATE | Inotify.IN_MODIFY | Inotify.IN_CLOSE_WRITE | Inotify.IN_ATTRIB | Inotify.IN_MOVED_FROM | Inotify.IN_MOVED_TO | Inotify.IN_DELETE | Inotify.IN_DELETE_SELF | Inotify.IN_MOVE_SELF | Inotify.IN_ONLYDIR | Inotify.IN_DONT_FOLLOW;
    wd := Inotify.inotify_add_watch(state.descriptor, native, mask);

    if wd < 0 {
        report_errno("inotify_add_watch");
        return false;
    }

    found, _ := HT.table_find(*watcher.watch_paths, wd);
    stored: string;

    if found {
        // A folder that was moved away and is back in the tree keeps its watch, under the path it has now.
        returned := false;
        index := 0;

        while index < state.moved.count {
            if state.moved[index].descriptor == wd {
                returned = true;
                B.array_unordered_remove_by_index(*state.moved, index);
            } else index += 1;
        }

        if !returned return true;

        stored = pooled_path(watcher.path_pool, path);
        if !stored return false;

        HT.table_set(*watcher.watch_paths, wd, stored);

        return true;
    }

    stored = pooled_path(watcher.path_pool, path);
    if stored && HT.table_add(*watcher.watch_paths, wd, stored) != null return true;

    if Inotify.inotify_rm_watch(state.descriptor, wd) != 0 {
        report_errno("inotify_rm_watch after registration allocation failure");
        state.failed = true;
    }

    return false;
}

register_tree :: (watcher: *$T/File_Watcher, state: *State, path: string) -> bool {
    Registration :: struct {
        watcher: *T;
        state: *State;
        success: bool = true;
    }

    request := Registration.{ watcher = watcher, state = state };

    visit :: (info: *U.File_Visit_Info, request: *Registration) {
        if info.had_error {
            request.success = false;
            return;
        }

        if info.is_directory && !info.is_symlink && !register_path(request.watcher, request.state, info.full_name) request.success = false;
    }

    walked := U.visit_files(path, true, *request, visit, visit_files = false, visit_directories = true, visit_symlinks = false, follow_directory_symlinks = false);

    return walked && request.success;
}

classify_inotify :: (flags: u32) -> File_Change_Event {
    result: File_Change_Event;
    if flags & Inotify.IN_CREATE result |= .ADDED;
    if flags & (Inotify.IN_MODIFY | Inotify.IN_CLOSE_WRITE) result |= .MODIFIED;
    if flags & Inotify.IN_ATTRIB result |= .ATTRIBUTES_CHANGED;
    if flags & Inotify.IN_MOVED_FROM result |= .MOVED | .MOVED_FROM;
    if flags & Inotify.IN_MOVED_TO result |= .MOVED | .MOVED_TO;
    if flags & Inotify.IN_MOVE_SELF result |= .MOVED;
    if flags & (Inotify.IN_DELETE | Inotify.IN_DELETE_SELF) result |= .REMOVED;

    return result;
}

path_below :: (path: string, root: string) -> bool {
    return path == root || (path.count > root.count && Strings.begins_with(path, root) && (root == "/" || path[root.count] == #char "/"));
}

// Drops the watches the move `cookie` took away.
remove_moved :: (watcher: *$T/File_Watcher, state: *State, cookie: u32) -> bool {
    index := 0;

    while index < state.moved.count {
        watch := state.moved[index];

        if watch.cookie != cookie {
            index += 1;
            continue;
        }

        if Inotify.inotify_rm_watch(state.descriptor, watch.descriptor) != 0 && cast(s32) Posix_Api_Errno.errno() != Posix_Api_Errno.EINVAL {
            report_errno("inotify_rm_watch");
            return false;
        }

        HT.table_remove(*watcher.watch_paths, watch.descriptor);
        B.array_unordered_remove_by_index(*state.moved, index);
    }

    return true;
}

// Gives the watches the move `cookie` took from `from` their paths under `to`.
move_paths :: (watcher: *$T/File_Watcher, state: *State, cookie: u32, from: string, to: string) -> bool {
    index := 0;

    while index < state.moved.count {
        watch := state.moved[index];

        if watch.cookie != cookie {
            index += 1;
            continue;
        }

        found, path := HT.table_find(*watcher.watch_paths, watch.descriptor);

        if found && path_below(path, from) {
            renamed := B.sprint("%%", to, string.{ path.count - from.count, path.data + from.count });

            defer B.free(renamed);
            replacement := pooled_path(watcher.path_pool, renamed);
            if !replacement return false;

            HT.table_set(*watcher.watch_paths, watch.descriptor, replacement);
        }

        B.array_unordered_remove_by_index(*state.moved, index);
    }

    return true;
}

handle_inotify :: (watcher: *$T/File_Watcher, state: *State, record: Event_Records.Record) -> bool {
    if record.flags & Inotify.IN_Q_OVERFLOW {
        for root: state.roots if !queue_event(state, root, .SCAN_CHILDREN | .MODIFIED) return false;
        return true;
    }

    found, root := HT.table_find(*watcher.watch_paths, record.descriptor);
    if !found return true; // Retired descriptors can still have queued IN_IGNORED.

    if record.flags & Inotify.IN_IGNORED {
        HT.table_remove(*watcher.watch_paths, record.descriptor);

        index := 0;

        while index < state.moved.count {
            if state.moved[index].descriptor == record.descriptor B.array_unordered_remove_by_index(*state.moved, index);
            else index += 1;
        }

        return true;
    }

    path := ifx record.name.count then join_path(root, string.{ record.name.count, record.name.data }) else B.copy_string(root);

    defer B.free(path);
    events := classify_inotify(record.flags);
    if record.flags & Inotify.IN_UNMOUNT events |= .SCAN_CHILDREN | .MODIFIED;
    if !queue_event(state, path, events) return false;
    if !watcher.watch_recursively return true;

    if record.flags & Inotify.IN_MOVED_FROM && record.flags & Inotify.IN_ISDIR {
        stored := pooled_path(watcher.path_pool, path);
        if !stored return false;
        B.array_add(*state.moves, Pending_Move.{ cookie = record.cookie, path = stored, deadline = B.seconds_since_init() + MOVE_PAIRING_SECONDS });

        for watched, wd: watcher.watch_paths if path_below(watched, path) B.array_add(*state.moved, Moved_Watch.{ record.cookie, wd });
    }

    if record.flags & Inotify.IN_MOVED_TO && record.flags & Inotify.IN_ISDIR {
        for move, index: state.moves {
            if move.cookie != record.cookie continue;
            if !move_paths(watcher, state, record.cookie, move.path, path) return false;
            B.array_ordered_remove_by_index(*state.moves, index);
            break;
        }
    }

    if record.flags & (Inotify.IN_CREATE | Inotify.IN_MOVED_TO) && record.flags & Inotify.IN_ISDIR {
        if !register_path(watcher, state, path) {
            // The directory can disappear before registration; report rescan and
            // keep watching the surviving parent rather than inventing a watch.
            return queue_event(state, root, .SCAN_CHILDREN | .MODIFIED);
        }

        if !register_tree(watcher, state, path) return queue_event(state, path, .SCAN_CHILDREN | .MODIFIED);
    }

    return true;
}

backend_drain :: (watcher: *$T/File_Watcher, state: *State) -> bool {
    if watcher.inotify_instance != state.descriptor || watcher.inotify_data != state.read_buffer || watcher.buffer_size != state.read_capacity || watcher.path_pool != state.path_storage {
        report_error("File_Watcher native input storage changed externally");
        return false;
    }

    if watcher.inotify_cursor < 0 || watcher.inotify_bytes_read < 0 || watcher.inotify_bytes_read > state.read_capacity || watcher.inotify_cursor > watcher.inotify_bytes_read {
        report_error("File_Watcher invalid public notification buffer extent");
        return false;
    }

    while true {
        while watcher.inotify_cursor < watcher.inotify_bytes_read {
            bytes: [] u8 = .{ watcher.inotify_bytes_read, cast(*u8) watcher.inotify_data };
            record, next, valid := Event_Records.inotify_record(bytes, watcher.inotify_cursor);

            if !valid {
                report_error("File_Watcher malformed inotify record");
                return false;
            }

            watcher.inotify_cursor = cast(s32) next;
            if !handle_inotify(watcher, state, record) return false;
        }

        count := Posix_Api_Files.read(state.descriptor, watcher.inotify_data, cast(Posix_Api_Types.size_t) watcher.buffer_size);
        if count < 0 {
            error := cast(s32) Posix_Api_Errno.errno();
            if error == Posix_Api_Errno.EINTR continue;
            if error == Posix_Api_Errno.EAGAIN break;

            report_errno("inotify read");

            return false;
        }

        if count == 0 {
            report_error("File_Watcher unexpected inotify EOF");
            return false;
        }

        watcher.inotify_bytes_read = count;
        watcher.inotify_cursor = 0;
    }

    now := B.seconds_since_init();
    index: int;

    while index < state.moves.count {
        move := state.moves[index];
        if now < move.deadline {
            index += 1;
            continue;
        }

        if !remove_moved(watcher, state, move.cookie) return false;

        B.array_ordered_remove_by_index(*state.moves, index);
    }

    return true;
}

backend_active :: (watcher: *$T/File_Watcher) -> bool {
    return watcher.watch_paths.count > 0;
}

backend_deinit :: (watcher: *$T/File_Watcher, state: *State) -> bool {
    if state.descriptor >= 0 {
        status := Posix_Api_Files.close(state.descriptor);
        error := cast(s32) Posix_Api_Errno.errno();

        // Linux closes the fd even on EINTR; retrying could close a reused fd.
        state.descriptor = -1;

        if status != 0 {
            report_errno("inotify close");
            if error != Posix_Api_Errno.EINTR state.failed = true;
        }
    }

    state.owner.proc(.FREE, 0, state.read_capacity, state.read_buffer, state.owner.data);
    HT.deinit(*watcher.watch_paths);
    Pool.release(state.path_storage);
    state.owner.proc(.FREE, 0, size_of(Pool.Pool), state.path_storage, state.owner.data);
    B.array_free(state.moves);
    B.array_free(state.moved);

    return true;
}

#scope_file

// How long a directory moved out waits for the matching moved-in event.
MOVE_PAIRING_SECONDS :: 0.1;
