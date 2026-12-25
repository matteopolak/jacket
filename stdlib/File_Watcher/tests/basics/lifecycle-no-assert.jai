// test: skip_on(.ANDROID, .IOS, .WASM, reason = "File_Watcher has no Android, iOS or wasm backend")
// Reviewed lifecycle API; essential lock release must survive optional assertions.
#import "Basic";
F :: #import "File_Watcher";

receive :: (watcher: *F.File_Watcher, change: *F.File_Change, user_data: *void) {}

main :: () {
    for iteration: 0..7 {
        watcher: F.File_Watcher;
        if !F.init(*watcher, receive) exit(2);

        changed, waiting, delay := F.process_changes(*watcher);
        if changed || waiting || delay != 0 exit(3);

        F.deinit(*watcher);
        if watcher.pool exit(4);

        F.deinit(*watcher);
        F.deinit(watcher);
    }

    print("ok\n");
}

//= stdout
//| ok
