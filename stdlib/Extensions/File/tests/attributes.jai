// `set_modified`, `set_permissions`, `same_file`, and `copy` keeping the permissions.
#import "Basic";
F :: #import "Extensions/File";

#if OS != .WASM {
    check :: (failure: F.Fs_Failure, location := #caller_location) {
        assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
    }

    modified_time_is_set :: () {
        folder := F.make_temp_dir("jai-attr-test-");

        defer F.remove_temp_dir(*folder);

        path := F.join(folder.path, "a.txt");

        check(F.write_text(path, "a"));

        // Whole seconds survive on every file system; the fraction does where the system keeps it.
        want: s64 = 1500000000 * 1000000000;

        check(F.set_modified(path, want));

        info, failure := F.stat(path);

        check(failure);
        assert(info.modified_ns / 1000000000 == 1500000000, "seconds: %", info.modified_ns);

        check(F.set_modified(path, want + 250000000));
        info, failure = F.stat(path);
        check(failure);
        assert(info.modified_ns >= want && info.modified_ns <= want + 250000000);

        assert(F.set_modified(F.join(folder.path, "none"), want).error == .NOT_FOUND);
        assert(F.set_modified("", want).error == .INVALID);
    }

    permissions_are_set :: () {
        folder := F.make_temp_dir("jai-attr-test-");

        defer F.remove_temp_dir(*folder);

        path := F.join(folder.path, "a.txt");

        check(F.write_text(path, "a"));

        check(F.set_permissions(path, 0x124));
        info, failure := F.stat(path);

        check(failure);
        assert(info.permissions & 0x80 == 0, "read-only: %", info.permissions);

        check(F.set_permissions(path, 0x1A4));
        info, failure = F.stat(path);
        check(failure);
        assert(info.permissions & 0x80 != 0);

        #if OS != .WINDOWS {
            check(F.set_permissions(path, 0x1A0));
            info, failure = F.stat(path);
            check(failure);
            assert(info.permissions == 0x1A0, "bits: %", info.permissions);
        }

        assert(F.set_permissions(F.join(folder.path, "none"), 0x1A4).error == .NOT_FOUND);
        assert(F.set_permissions("", 0x1A4).error == .INVALID);
    }

    copy_keeps_permissions :: () {
        folder := F.make_temp_dir("jai-attr-test-");

        defer F.remove_temp_dir(*folder);

        from := F.join(folder.path, "a.txt");
        to := F.join(folder.path, "b.txt");

        check(F.write_text(from, "a"));
        check(F.set_permissions(from, 0x124));
        defer F.set_permissions(from, 0x1A4);

        check(F.copy(from, to));
        defer F.set_permissions(to, 0x1A4);

        info, failure := F.stat(to);

        check(failure);
        assert(info.permissions & 0x80 == 0, "copy is read-only: %", info.permissions);

        #if OS != .WINDOWS {
            check(F.set_permissions(from, 0x1A0));
            check(F.copy(from, F.join(folder.path, "c.txt")));
            info, failure = F.stat(F.join(folder.path, "c.txt"));
            check(failure);
            assert(info.permissions == 0x1A0);
        }
    }

    same_file_follows_the_file :: () {
        folder := F.make_temp_dir("jai-attr-test-");

        defer F.remove_temp_dir(*folder);

        a := F.join(folder.path, "a.txt");
        b := F.join(folder.path, "b.txt");

        check(F.write_text(a, "x"));
        check(F.write_text(b, "x"));

        same, failure := F.same_file(a, a);

        check(failure);
        assert(same);

        same, failure = F.same_file(a, b);
        check(failure);
        assert(!same);

        // A path that goes round through a folder name is still the same file.
        check(F.make_dir(F.join(folder.path, "sub")));
        same, failure = F.same_file(a, F.join(folder.path, "sub/../a.txt"));
        check(failure);
        assert(same);

        _, failure = F.same_file(a, F.join(folder.path, "none"));
        assert(failure.error == .NOT_FOUND);
        _, failure = F.same_file("", a);
        assert(failure.error == .INVALID);
    }
}

main :: () {
    #if OS != .WASM {
        modified_time_is_set();
        permissions_are_set();
        copy_keeps_permissions();
        same_file_follows_the_file();
    }

    print("ok\n");
}

//= stdout
//| ok
