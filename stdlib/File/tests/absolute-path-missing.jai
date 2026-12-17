// test: only(.LINUX,.MACOS)
#import "Basic";
#import "String";
F :: #import "File";

// A path that does not exist gets its lexical absolute form: the working directory joined on, `.` and `..` removed,
// symbolic links not looked at.
main :: () {
    cwd := get_working_directory();

    defer free(cwd);

    {
        path, ok := F.get_absolute_path("no-such-dir/./sub/../leaf");

        defer free(path);
        expected := join(cwd, "/no-such-dir/leaf");

        defer free(expected);
        assert(ok);
        assert(path == expected);
    }

    {
        path, ok := F.get_absolute_path("/no-such-root-dir/a//b/../../c/");

        defer free(path);
        assert(ok && path == "/no-such-root-dir/c");
    }

    {
        path, ok := F.get_absolute_path("/no-such-root-dir/../../..");

        defer free(path);
        assert(ok && path == "/");
    }

    {
        // An existing path is still resolved through the file system.
        path, ok := F.get_absolute_path(".");

        defer free(path);
        assert(ok && path.count > 0 && path[0] == #char "/");
    }

    // An empty name is not a path.
    _, empty_ok := F.get_absolute_path("");

    assert(!empty_ok);
    print("ok\n");
}

// Cites: [@exercism/jai, exercises/shared/generator/canonical_data.jai:23], [@gmoshkin/dotfiles, jai/clipboard.jai:57]
//= stdout
//| ok
