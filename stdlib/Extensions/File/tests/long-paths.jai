// Paths longer than the 260 characters Windows allows without the `\\?\` prefix, through
// Extensions/File, File and File_Utilities. Other systems allow them as they are.
#import "Basic";
#import "String";
LongFs :: #import "Extensions/File";
Old :: #import "File";
Utilities :: #import "File_Utilities";
#import "Extensions/Testing";

#if OS != .WASM {
    long_paths_work :: () {
        folder, made := LongFs.make_temp_dir("jai-long-path-");

        assert(!LongFs.failed(made), "%", LongFs.describe(made));
        defer LongFs.remove_temp_dir(*folder);

        failures := 0;

        check :: (passed: bool, what: string, failures: *int) {
            if passed return;

            print("failed: %\n", what);
            failures.* += 1;
        }

        segment: [90] u8;

        for *segment it.* = #char "d";

        name := cast(string) segment;
        base := folder.path;

        #if OS == .WINDOWS {
            through_share := tprint("\\\\localhost\\%$%", slice(base, 0, 1), slice(base, 2, base.count - 2));
        }

        roots: [2] string;

        roots[0] = base;

        #if OS == .WINDOWS {
            // The share form of the temporary folder, `\\?\UNC\` behind the prefix, needs the administrative share.
            if LongFs.is_directory(through_share) {
                roots[1] = through_share;
            } else {
                print("no administrative share: share paths are not checked\n");
            }
        }

        for root: roots {
            if !root continue;

            // Forward slashes, `.` and `..` are part of the point: Windows stops reading them behind `\\?\`.
            first := tprint("%/%", root, name);
            deep := tprint("%/./%/x/../%", first, name, name);

            assert(deep.count > 260);

            failure := LongFs.make_dir(deep, parents = true);

            check(!LongFs.failed(failure), tprint("make_dir %: %", deep.count, LongFs.describe(failure)), *failures);
            check(LongFs.is_directory(deep), "is_directory", *failures);

            file := tprint("%/a.txt", deep);
            moved := tprint("%/b.txt", deep);

            failure = LongFs.write_text(file, "long");
            check(!LongFs.failed(failure), tprint("write_text: %", LongFs.describe(failure)), *failures);

            text, read := LongFs.read_text(file);

            defer free(text);

            check(!LongFs.failed(read) && text == "long", tprint("read_text: %", LongFs.describe(read)), *failures);

            entries, listed, _ := LongFs.list(deep);

            defer LongFs.free_entries(entries);

            check(!LongFs.failed(listed) && entries.count == 1 && entries[0].path == "a.txt", tprint("list: % %", LongFs.describe(listed), entries.count), *failures);

            failure = LongFs.move(file, moved);
            check(!LongFs.failed(failure), tprint("move: %", LongFs.describe(failure)), *failures);
            check(LongFs.is_file(moved) && !LongFs.exists(file), "moved", *failures);

            failure = LongFs.erase(moved);
            check(!LongFs.failed(failure), tprint("erase: %", LongFs.describe(failure)), *failures);

            check(Old.write_entire_file(file, "old"), "File.write_entire_file", *failures);

            old_text, old_read := Old.read_entire_file(file);

            defer free(old_text);

            check(old_read && old_text == "old", "File.read_entire_file", *failures);
            check(Utilities.file_exists(file), "File_Utilities.file_exists", *failures);
            found := Utilities.file_list(deep);

            defer {
                for found free(it);
                array_free(found);
            }

            check(found.count == 1, "File_Utilities.file_list", *failures);
            check(Old.file_move(file, moved), "File.file_move", *failures);
            check(Old.file_delete(moved), "File.file_delete", *failures);

            other := tprint("%/%", deep, name);

            check(Old.make_directory_if_it_does_not_exist(other), "File.make_directory_if_it_does_not_exist", *failures);
            check(Old.delete_directory(other), "File.delete_directory", *failures);

            // Written long and short once `./` is taken out: Windows counts it as written.
            dots: [300] u8;

            for *dots it.* = ifx it_index % 2 then #char "/" else #char ".";

            padded := tprint("%/%c.txt", root, cast(string) dots);

            failure = LongFs.write_text(padded, "padded");
            check(!LongFs.failed(failure), tprint("write_text written long: %", LongFs.describe(failure)), *failures);
            check(LongFs.is_file(tprint("%/c.txt", root)), "written long", *failures);
            failure = LongFs.erase(padded);
            check(!LongFs.failed(failure), tprint("erase written long: %", LongFs.describe(failure)), *failures);

            failure = LongFs.remove_tree(first);
            check(!LongFs.failed(failure) && !LongFs.exists(first), tprint("remove_tree: %", LongFs.describe(failure)), *failures);
        }

        assert(failures == 0, "% operations failed on long paths", failures);
    }

    long_paths_work_test :: (t: *Test) {
        long_paths_work();
    } @test
}
