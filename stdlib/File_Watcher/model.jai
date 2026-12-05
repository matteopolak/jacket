// The kinds of change a watcher reports. A [File_Change] combines the kinds seen for one path.
// Sources: [@davidcolson/photon, source/watcher.jai:21], [@eliancordoba/jai-raylib-hot-module-reload, watcher.jai:9], [@tackwin/ground, Win32_Platform.jai:244]
File_Change_Event :: enum_flags u32 {
    ADDED;
    MODIFIED;
    MOVED;
    MOVED_FROM;
    MOVED_TO;
    ATTRIBUTES_CHANGED;
    REMOVED;
    // The system lost track of changes below this path: look at everything under it again.
    SCAN_CHILDREN;

    ALL_EVENTS :: ADDED | MODIFIED | MOVED | MOVED_FROM | MOVED_TO | ATTRIBUTES_CHANGED | REMOVED | SCAN_CHILDREN;
}

// One path that changed, handed to the callback by `process_changes`.
// Sources: [@qiekn/ootss-cmd, src/platform/windows/hotloader.jai:57], [@breush/lava-jai, modules/Magma/vulkan/engine.jai:245], [@eliancordoba/jai-raylib-hot-module-reload, watcher.jai:30]
File_Change :: struct {
    full_path: string;
    events: File_Change_Event;
    // Seconds since program start at the last change merged into this record.
    time_of_last_change: float;
}

// Watches folders and reports their changes through a callback. Set it up with `init`, release it with `deinit`.
// `User_Data` is the type of the pointer passed back to the callback.
// Sources: [@breush/lava-jai, modules/Magma/vulkan/engine.jai:65], [@davidcolson/photon, source/watcher.jai:16], [@eliancordoba/jai-raylib-hot-module-reload, watcher.jai:7]
File_Watcher :: struct(User_Data := void) {
    File_Watcher_Callback :: #type (watcher: *File_Watcher(User_Data), change: *File_Change, data: *User_Data);

    callback: File_Watcher_Callback;
    user_data: *User_Data;
    events_to_watch: File_Change_Event;
    // How long a path must be quiet before its changes are reported, so a burst of writes to one file gives one
    // report. `0` reports at the next `process_changes`. Must be finite and not negative.
    merge_window_seconds := 0.1;
    // Whether the sub-folders of watched folders are watched too, also ones made later. Set it before `add_directories`.
    watch_recursively := true;
    // The size of the system's event buffer for each watched folder; on Linux a burst of changes that overflows it is
    // reported as `SCAN_CHILDREN`. Set it before `init`; it must be positive.
    buffer_size: s32 = DEFAULT_BUFFER_SIZE;

    // Changes found but not yet delivered.
    changes: [..] File_Change;
    // Identifies the watcher's private state; null when it is not set up.
    pool: *Memory_Pool.Pool;

    #if OS == .MACOS {
        event_streams: [..] *void;
    } else #if OS == .LINUX {
        inotify_instance: s32 = -1;
        inotify_data: *void;
        inotify_bytes_read: s64;
        inotify_cursor: s32;
        path_pool: *Memory_Pool.Pool;
        // Watched folder paths by inotify descriptor.
        watch_paths: Table_Impl.Table(s32, string);
    } else #if OS == .WINDOWS {
        directories: [..] *Directory_Info;
    }
}

#scope_module
// The size in bytes of the buffer that receives change events when none is given.
DEFAULT_BUFFER_SIZE :: 8000;
#scope_export

#scope_file
Memory_Pool :: #import "Pool";
Table_Impl :: #import "Hash_Table";
