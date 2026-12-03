// The public records of the file watcher. The backend-specific fields hold state that the matching
// backend file in this folder manages.

// What happened to a path. A rename can arrive as two MOVED events, one per path; MOVED_FROM and MOVED_TO
// mark the old and the new side when the backend can tell them apart. SCAN_CHILDREN asks the caller to
// look at the children of a directory itself.
File_Change_Event :: enum_flags {
    ADDED;
    MODIFIED;
    MOVED;
    MOVED_FROM;
    MOVED_TO;
    ATTRIBUTES_CHANGED;
    REMOVED;
    SCAN_CHILDREN;

    ALL_EVENTS :: ADDED | MODIFIED | MOVED | ATTRIBUTES_CHANGED | REMOVED;
}

// One path and everything that happened to it within the merge window.
File_Change :: struct {
    full_path: string;
    events: File_Change_Event;
    // Seconds since program start (`seconds_since_init`) when the path last changed.
    time_of_last_change := 0.0;
}

// The size of the buffer the operating system fills with events, in bytes.
DEFAULT_BUFFER_SIZE :: 8000;

// Linux reports changes through inotify.
OS_HAS_INOTIFY :: OS == .LINUX || OS == .ANDROID;

File_Watcher :: struct(User_Data: Type = void) {
    File_Watcher_Callback :: #type (watcher: *File_Watcher(User_Data), change: *File_Change, user_data: *User_Data);

    callback: File_Watcher_Callback;
    user_data: *User_Data;

    events_to_watch: File_Change_Event;
    merge_window_seconds: float;
    watch_recursively: bool;
    // Log every change before its callback runs.
    verbose: bool;
    buffer_size: s32;

    pool: *Model_Pool.Pool;
    changes: [..] File_Change;

    #if OS == .WINDOWS {
        directories: [..] *Directory_Info;
    }

    #if OS_HAS_INOTIFY {
        inotify_instance: s32 = -1;
        inotify_data: *void;
        inotify_bytes_read: s64;
        inotify_cursor: s32;
        path_pool: *Model_Pool.Pool;
        // The path of each watch descriptor.
        watch_paths: Model_Tables.Table(s32, string);
    }

    #if OS == .MACOS {
        event_streams: [..] Model_Apple.FSEventStreamRef;
    }
}

#scope_file
Model_Pool :: #import "Pool";
#if OS_HAS_INOTIFY Model_Tables :: #import "Hash_Table";
#if OS == .MACOS Model_Apple :: #import "macOS";
