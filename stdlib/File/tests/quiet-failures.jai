#import "Basic";
F :: #import "File";

// A missing file is an ordinary answer: the result says so and nothing is printed.
main :: () {
    name := "quiet-failures-absent.txt";

    text, ok := F.read_entire_file(name);

    assert(!ok && text.count == 0);

    _, opened := F.file_open(name);

    assert(!opened);

    // A folder is not a file to read, though the C library of some systems opens one and reports an endless length.
    _, opened = F.file_open(".");
    assert(!opened);

    _, ok = F.read_entire_file(".");
    assert(!ok);

    info, mapped := F.map_entire_file_start(name);

    assert(!mapped && info.data.count == 0);

    // Asking for the log still works: this is the one line on standard error.
    _, ok = F.read_entire_file(name, log_errors = true);
    assert(!ok);

    print("ok\n");
}

// Cites: [@jblow-stream-2023-09-07-late-night-tired-sokoban-error-log, 0:15:22], [@jblow-stream-2021-03-22-sidney-coleman-tuesdays-2, 5:00:17]
//= stdout
//| ok
//= stderr
//| file_open failed
