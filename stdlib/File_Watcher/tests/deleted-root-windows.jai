// test: only(.WINDOWS) timeout(60)
// Deleting one watched folder reports it removed and leaves the watcher watching the others.
// Ours: found by review of the module.
#import "Basic";
W :: #import "File_Watcher";
F :: #import "File";
U :: #import "File_Utilities";
Files :: #import "Extensions/File";

wanted: string;
wanted_events: W.File_Change_Event;
seen: bool;

changed :: (watcher: *W.File_Watcher(void), change: *W.File_Change, data: *void) {
    if change.full_path == wanted && (change.events & wanted_events) seen = true;
}

wait_for :: (watcher: *W.File_Watcher(void), path: string, events: W.File_Change_Event) {
    wanted = path;
    wanted_events = events;
    seen = false;

    for 1..300 {
        _, watching := W.process_changes(watcher);
        assert(watching, "the watcher failed");

        if seen return;

        sleep_milliseconds(10);
    }

    assert(false, "no change reported for %", path);
}

main :: () {
    path := tprint("%/jai-watch-deleted", Files.temp_root());

    U.delete_directory_tree(path);
    assert(F.make_directory_if_it_does_not_exist(path, recursive = true));

    // Named as the watcher will name it: Windows expands a short name such as `RUNNER~1` only for what exists.
    made, ok := F.get_absolute_path(path);

    assert(ok);
    for *made if it.* == #char "\\" it.* = #char "/";

    first := tprint("%/first", made);
    second := tprint("%/second", made);

    assert(F.make_directory_if_it_does_not_exist(first, recursive = true));
    assert(F.make_directory_if_it_does_not_exist(second, recursive = true));

    watcher: W.File_Watcher(void);

    assert(W.init(*watcher, changed, events_to_watch = .ALL_EVENTS, watch_recursively = true));
    defer W.deinit(*watcher);

    assert(W.add_directories(*watcher, first, second));
    assert(F.delete_directory(first));
    wait_for(*watcher, first, .REMOVED);

    assert(F.write_entire_file(tprint("%/file", second), "x"));
    wait_for(*watcher, tprint("%/file", second), .ADDED | .MODIFIED);

    assert(U.delete_directory_tree(made));
    print("ok\n");
}

//= stdout
//| ok
