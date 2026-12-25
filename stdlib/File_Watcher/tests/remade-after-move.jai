// test: only(.LINUX) timeout(60)
// A folder moved out of the tree and made again at once stays watched after the move is given up on.
// Ours: found by review of the module.
#import "Basic";
W :: #import "File_Watcher";
F :: #import "File";
U :: #import "File_Utilities";
Files :: #import "Extensions/File";

wanted: string;
seen: bool;

changed :: (watcher: *W.File_Watcher(void), change: *W.File_Change, data: *void) {
    if change.full_path == wanted seen = true;
}

wait_for :: (watcher: *W.File_Watcher(void), path: string) {
    wanted = path;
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
    made, ok := F.get_absolute_path(tprint("%/jai-watch-remade", Files.temp_root()));

    assert(ok);
    U.delete_directory_tree(made);
    assert(F.make_directory_if_it_does_not_exist(tprint("%/root/a/deep", made), recursive = true));

    root := tprint("%/root", made);
    watcher: W.File_Watcher(void);

    assert(W.init(*watcher, changed, events_to_watch = .ALL_EVENTS, watch_recursively = true));
    defer W.deinit(*watcher);

    assert(W.add_directories(*watcher, root));

    // Moved out, and made again before the watcher looks: the old folder's watches are the ones to drop.
    assert(F.file_move(tprint("%/a", root), tprint("%/outside", made)));
    assert(F.make_directory_if_it_does_not_exist(tprint("%/a/deep", root), recursive = true));
    wait_for(*watcher, tprint("%/a", root));

    for 1..100 {
        _, watching := W.process_changes(*watcher);
        assert(watching, "the watcher failed");
        sleep_milliseconds(10);
    }

    assert(F.write_entire_file(tprint("%/a/file", root), "x"));
    wait_for(*watcher, tprint("%/a/file", root));
    assert(F.write_entire_file(tprint("%/a/deep/file", root), "x"));
    wait_for(*watcher, tprint("%/a/deep/file", root));

    // Renamed inside the tree: the watches follow.
    assert(F.file_move(tprint("%/a/deep", root), tprint("%/a/renamed", root)));
    wait_for(*watcher, tprint("%/a/renamed", root));
    assert(F.write_entire_file(tprint("%/a/renamed/file", root), "y"));
    wait_for(*watcher, tprint("%/a/renamed/file", root));

    // Moved out and straight back under another name: the watches stay, under the new path.
    assert(F.file_move(tprint("%/a", root), tprint("%/away", made)));
    assert(F.file_move(tprint("%/away", made), tprint("%/back", root)));
    wait_for(*watcher, tprint("%/back", root));

    for 1..100 {
        _, watching := W.process_changes(*watcher);

        assert(watching, "the watcher failed");
        sleep_milliseconds(10);
    }

    assert(F.write_entire_file(tprint("%/back/renamed/again", root), "z"));
    wait_for(*watcher, tprint("%/back/renamed/again", root));

    assert(U.delete_directory_tree(made));
    print("ok\n");
}

//= stdout
//| ok
