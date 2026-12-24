// Synchronise, then again each time something in either folder changes.

Watch :: struct {
    dirty: bool;
}

changed :: (watcher: *File_Watcher(Watch), change: *File_Change, watch: *Watch) {
    name := F.file_name(change.full_path);
    if name == STATE_NAME || contains(name, ".mirror-tmp") return;
    watch.dirty = true;
}

watch_folders :: (a: *Folder_Peer, b: *Folder_Peer, state_file: string, rounds: int) -> bool {
    watch: Watch;
    watcher: File_Watcher(Watch);

    if !init(*watcher, changed, *watch) return false;

    defer deinit(*watcher);
    if !add_directories(*watcher, a.root) || !add_directories(*watcher, b.root) return false;

    _, ok := synchronise(a, b, state_file);
    if !ok return false;

    print("watching\n");

    done := 0;
    while rounds == 0 || done < rounds {
        sleep_milliseconds(100);
        process_changes(*watcher);
        if !watch.dirty continue;

        watch.dirty = false;
        result, _ := synchronise(a, b, state_file);
        if result.copied || result.deleted || result.conflicts done += 1;

        reset_temporary_storage();
    }

    return true;
}
