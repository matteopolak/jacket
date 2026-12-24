// Ours: extraction of symbolic and hard links, permission bits and `strip_components`, and the archives that try to escape.
#if OS != .WASM {
    #import "Basic";
    #import "Extensions/Archive";
    #import "Extensions/Testing";
    Links_Fs :: #import "Extensions/File";

    links_tar :: (items: [] Archive_Item) -> Archive, [] u8 {
        bytes, error := encode_archive(items, .TAR);

        assert(error.kind == .NONE);
        archive, failure := read_archive(bytes, .TAR);

        assert(failure.kind == .NONE);

        return archive, bytes;
    }

    // Windows makes a symbolic link only for a user who may (developer mode or an administrator); a hard link on NTFS needs neither.
    links_can_be_made :: (t: *Test) -> bool {
        folder := Links_Fs.join(temp_dir(t), "probe");

        if Links_Fs.failed(Links_Fs.make_dir(folder)) return false;
        if Links_Fs.failed(Links_Fs.write_text(Links_Fs.join(folder, "target"), "x")) return false;

        return !Links_Fs.failed(Links_Fs.make_link(Links_Fs.join(folder, "link"), "target"));
    }

    links_dest_is_empty :: (path: string) -> bool {
        entries, failure, _ := Links_Fs.list(path);
        defer Links_Fs.free_entries(entries);

        return !Links_Fs.failed(failure) && entries.count == 0;
    }

    hard_links_inside_the_folder :: (t: *Test) {
        dest := temp_dir(t);
        archive, bytes := links_tar(Archive_Item.[
            .{ name = "d/", kind = .DIRECTORY },
            .{ name = "d/a.txt", data = cast([] u8) "hi" },
            .{ name = "copy", kind = .HARDLINK, link = "d/a.txt" },
            .{ name = "d/again", kind = .HARDLINK, link = "d/a.txt" },
        ]);

        defer free(bytes.data);
        defer free(*archive);
        error := extract(*archive, dest);

        require(error.kind == .NONE);

        for path: string.["d/a.txt", "copy", "d/again"] {
            info, failure := Links_Fs.stat(Links_Fs.join(dest, path), follow_links = false);

            expect(!Links_Fs.failed(failure) && info.kind == .FILE, path);
            text, read_failure := Links_Fs.read_text(Links_Fs.join(dest, path));

            defer free(text);

            expect(!Links_Fs.failed(read_failure) && text == "hi", path);
        }

        // One file under three names: a change through one shows in the others.
        require(!Links_Fs.failed(Links_Fs.write_text(Links_Fs.join(dest, "copy"), "changed", .APPEND)));
        text, read_failure := Links_Fs.read_text(Links_Fs.join(dest, "d/a.txt"));

        defer free(text);

        expect(!Links_Fs.failed(read_failure) && text == "hichanged");
    } @test

    symlinks_inside_the_folder :: (t: *Test) {
        if !links_can_be_made(t) skip(t, "this user may not create symlinks");

        dest := temp_dir(t);
        archive, bytes := links_tar(Archive_Item.[
            .{ name = "d/", kind = .DIRECTORY },
            .{ name = "d/a.txt", data = cast([] u8) "hi" },
            .{ name = "d/ln", kind = .SYMLINK, link = "a.txt" },
            .{ name = "up", kind = .SYMLINK, link = "d/a.txt" },
            .{ name = "d/back", kind = .SYMLINK, link = "../d/a.txt" },
            .{ name = "d/self", kind = .SYMLINK, link = "." },
        ]);

        defer free(bytes.data);
        defer free(*archive);
        error := extract(*archive, dest);

        require(error.kind == .NONE);

        for path: string.["d/ln", "up", "d/back"] {
            info, failure := Links_Fs.stat(Links_Fs.join(dest, path), follow_links = false);

            expect(!Links_Fs.failed(failure) && info.kind == .LINK, path);
            text, read_failure := Links_Fs.read_text(Links_Fs.join(dest, path));

            defer free(text);

            expect(!Links_Fs.failed(read_failure) && text == "hi", path);
        }
    } @test

    links_that_escape_write_nothing :: (t: *Test) {
        cases := Archive_Item.[
            .{ name = "x", kind = .SYMLINK, link = "../out" },
            .{ name = "d/x", kind = .SYMLINK, link = "../../out" },
            .{ name = "x", kind = .SYMLINK, link = "/etc/passwd" },
            .{ name = "x", kind = .SYMLINK, link = "a/../../out" },
            .{ name = "x", kind = .SYMLINK, link = ".." },
            .{ name = "x", kind = .SYMLINK, link = "a\\..\\..\\out" },
            .{ name = "x", kind = .SYMLINK, link = "C:/out" },
            .{ name = "x", kind = .SYMLINK, link = "" },
            .{ name = "x", kind = .HARDLINK, link = "missing" },
            .{ name = "x", kind = .HARDLINK, link = "../out" },
            .{ name = "x", kind = .HARDLINK, link = "/etc/passwd" },
            .{ name = "x", kind = .HARDLINK, link = "x" },
        ];

        for cases {
            dest := tprint("%/%", temp_dir(t), it_index);

            require(!Links_Fs.failed(Links_Fs.make_dir(dest)));
            archive, bytes := links_tar(Archive_Item.[.{ name = "a", data = cast([] u8) "a" }, it]);

            defer free(bytes.data);
            defer free(*archive);
            error := extract(*archive, dest);

            expect(error.kind == .PATH, tprint("case % (%)", it_index, it.link));
            expect(links_dest_is_empty(dest), tprint("case % wrote something", it_index));
        }
    } @test

    links_refused :: (t: *Test, items: [] Archive_Item, label: string) {
        dest := tprint("%/%", temp_dir(t), label);

        require(!Links_Fs.failed(Links_Fs.make_dir(dest)));
        archive, bytes := links_tar(items);

        defer free(bytes.data);
        defer free(*archive);
        error := extract(*archive, dest);

        expect(error.kind == .PATH, label);
        expect(links_dest_is_empty(dest), label);
    }

    links_do_not_leave_through_other_links :: (t: *Test) {
        // Lexically `x/up/..` stays inside, but `x/up` is the folder itself, so the `..` goes above it.
        links_refused(t, .[.{ name = "x/", kind = .DIRECTORY }, .{ name = "x/up", kind = .SYMLINK, link = ".." }, .{ name = "evil", kind = .SYMLINK, link = "x/up/.." }], "through-a-link");
        links_refused(t, .[.{ name = "evil", kind = .SYMLINK, link = "s/.." }, .{ name = "s", kind = .SYMLINK, link = "." }], "through-a-later-link");
        // A file system that ignores case follows `S` to the link `s`.
        links_refused(t, .[.{ name = "s", kind = .SYMLINK, link = "." }, .{ name = "evil", kind = .SYMLINK, link = "S/.." }], "through-another-spelling");

        if !links_can_be_made(t) skip(t, "this user may not create symlinks");

        archive, bytes := links_tar(Archive_Item.[
            .{ name = "d/e/a.txt", data = cast([] u8) "hi" },
            .{ name = "ln", kind = .SYMLINK, link = "d/e/../e/a.txt" },
        ]);

        defer free(bytes.data);
        defer free(*archive);
        expect(extract(*archive, temp_dir(t)).kind == .NONE);
    } @test

    links_are_never_parents_and_hard_links_need_files :: (t: *Test) {
        links_refused(t, .[.{ name = "ln", kind = .SYMLINK, link = "." }, .{ name = "ln/file", data = cast([] u8) "x" }], "below-a-link");
        links_refused(t, .[.{ name = "d/", kind = .DIRECTORY }, .{ name = "ln", kind = .HARDLINK, link = "d" }], "hard-link-to-a-folder");
        links_refused(t, .[.{ name = "s", kind = .SYMLINK, link = "." }, .{ name = "h", kind = .HARDLINK, link = "s" }], "hard-link-to-a-link");
        links_refused(t, .[.{ name = "h", kind = .HARDLINK, link = "f" }, .{ name = "f", data = cast([] u8) "x" }], "hard-link-before-its-file");
    } @test

    links_in_the_way_are_not_followed :: (t: *Test) {
        outside := tprint("%/outside", temp_dir(t));
        dest := tprint("%/dest", temp_dir(t));

        require(!Links_Fs.failed(Links_Fs.make_dir(outside)));
        require(!Links_Fs.failed(Links_Fs.make_dir(dest)));

        if Links_Fs.failed(Links_Fs.make_link(Links_Fs.join(dest, "sub"), outside)) skip(t, "this user may not create symlinks");

        archive, bytes := links_tar(Archive_Item.[.{ name = "sub/file", data = cast([] u8) "bad" }]);

        defer free(bytes.data);
        defer free(*archive);
        error := extract(*archive, dest);

        expect(error.kind == .IO);
        expect(links_dest_is_empty(outside));
    } @test

    // `levels` folders called "a", each ending in `/`.
    links_folders :: (levels: int) -> string {
        builder: String_Builder;

        for 1..levels append(*builder, "a/");

        return builder_to_string(*builder,, temp);
    }

    // The checks before anything is written cost one step a folder: hashing every leading part of each path instead took
    // minutes for deep ones. A link's target walks the folders the same way.
    deep_names_are_checked_in_linear_time :: (t: *Test) {
        // Sixteen times as deep takes about sixteen times as long, and far over a hundred when each step costs the depth
        // again. The fastest of five runs each, taken in turn, so other work on the machine counts for less.
        shallow, deep: float64 = 1.0e9;

        for 1..5 {
            shallow = min(shallow, seconds_to_refuse(t, 125));
            deep = min(deep, seconds_to_refuse(t, 2000));
        }

        expect(deep < shallow * 48, tprint("% s, and % s for sixteen times the depth", shallow, deep));
    } @test

    // The time `extract` takes to refuse files and links in `levels` folders for the last link, which leaves.
    seconds_to_refuse :: (t: *Test, levels: int) -> float64 {
        folders := links_folders(levels);
        items: [..] Archive_Item;

        defer array_free(items);
        for 1..50 array_add(*items, .{ name = tprint("%f%", folders, it) });
        for 1..50 array_add(*items, .{ name = tprint("%l%", folders, it), kind = .SYMLINK, link = "../a/../a/../a/../a/../a/f1" });

        // The last link leaves, so all the others are checked and nothing is written.
        array_add(*items, .{ name = "out", kind = .SYMLINK, link = ".." });

        dest := temp_dir(t);
        archive, bytes := links_tar(items);

        defer free(bytes.data);
        defer free(*archive);
        start := current_time_monotonic();
        error := extract(*archive, dest);
        seconds, _ := to_float64_seconds(current_time_monotonic() - start);

        expect(error.kind == .PATH && error.entry == "out", tprint("% %", error.kind, error.message));
        expect(links_dest_is_empty(dest));

        return seconds;
    }

    paths_past_the_length_and_depth_limits_are_refused :: (t: *Test) {
        long := NewArray(65536, u8);

        defer array_free(long);
        memset(long.data, #char "x", long.count);

        // One past each limit, then at it: there the preflight goes on and refuses the link that follows.
        for over: bool.[true, false] {
            less := ifx over then 0 else 1;
            name := cast(string) ([] u8).{ long.count - less, long.data };
            cases := Archive_Item.[
                .{ name = name },
                .{ name = tprint("%f", links_folders(2048 - less)) },
                .{ name = "l", kind = .SYMLINK, link = name },
            ];
            messages := string.["extraction path longer than 65535 bytes", "extraction path deeper than 2048 names", "link target longer than 65535 bytes"];

            for item: cases {
                // A TAR cannot be written with so long a link target; a ZIP holds it as the entry's data.
                archive: Archive;
                bytes: [] u8;
                leaving := Archive_Item.{ name = "out", data = cast([] u8) ".." };

                if item.kind == .SYMLINK {
                    archive, bytes = zip_links(.[.{ name = "ln", data = cast([] u8) item.link }, .{ name = "ln-out", data = leaving.data }]);
                } else {
                    archive, bytes = links_tar(.[item, .{ name = "out", kind = .SYMLINK, link = ".." }]);
                }

                defer free(bytes.data);
                defer free(*archive);
                dest := tprint("%/%-%", temp_dir(t), over, it_index);

                require(!Links_Fs.failed(Links_Fs.make_dir(dest)));
                error := extract(*archive, dest);

                if over expect(error.kind == .LIMIT && error.message == messages[it_index], tprint("case %: % %", it_index, error.kind, error.message));
                else expect(error.kind == .PATH, tprint("case %: % %", it_index, error.kind, error.message));

                expect(links_dest_is_empty(dest));
            }
        }
    } @test

    links_modes_and_stripped_folders :: (t: *Test) {
        dest := temp_dir(t);
        archive, bytes := links_tar(Archive_Item.[
            .{ name = "pkg/", kind = .DIRECTORY },
            .{ name = "pkg/bin/", kind = .DIRECTORY },
            .{ name = "pkg/bin/run", data = cast([] u8) "#!", mode = 0x1ED },
            .{ name = "pkg/lib/real", data = cast([] u8) "lib" },
            .{ name = "pkg/lib/hard", kind = .HARDLINK, link = "pkg/lib/real" },
            .{ name = "top", data = cast([] u8) "skipped" },
        ]);

        defer free(bytes.data);
        defer free(*archive);

        expect(archive.entries[2].mode == 0x1ED && archive.entries[3].mode == 0x1A4);
        error := extract(*archive, dest, strip_components = 1);

        require(error.kind == .NONE);
        info, failure := Links_Fs.stat(Links_Fs.join(dest, "bin/run"));

        expect(!Links_Fs.failed(failure) && info.kind == .FILE);
        #if OS != .WINDOWS expect((info.permissions & 0x1C0) == 0x1C0 && (info.permissions & 0x2) == 0);
        expect(!Links_Fs.exists(Links_Fs.join(dest, "top")) && !Links_Fs.exists(Links_Fs.join(dest, "pkg")));
        text, hard_failure := Links_Fs.read_text(Links_Fs.join(dest, "lib/hard"));

        defer free(text);

        expect(!Links_Fs.failed(hard_failure) && text == "lib");
    } @test

    dot_folder_entries_are_the_destination :: (t: *Test) {
        // What `tar -cf x.tar -C folder .` writes.
        dest := temp_dir(t);
        archive, bytes := links_tar(Archive_Item.[
            .{ name = "./", kind = .DIRECTORY },
            .{ name = "./d/", kind = .DIRECTORY },
            .{ name = "./d/a.txt", data = cast([] u8) "hi" },
        ]);

        defer free(bytes.data);
        defer free(*archive);
        require(extract(*archive, dest).kind == .NONE);
        text, read_failure := Links_Fs.read_text(Links_Fs.join(dest, "d/a.txt"));

        defer free(text);

        expect(!Links_Fs.failed(read_failure) && text == "hi");
        links_refused(t, .[.{ name = ".", data = cast([] u8) "x" }], "file-named-as-the-destination");
        links_refused(t, .[.{ name = ".", kind = .SYMLINK, link = "a" }], "link-named-as-the-destination");
    } @test

    // A ZIP made on Unix holds a link's target as the entry's data, and marks the link by its mode.
    zip_links :: (items: [] Archive_Item) -> Archive, [] u8 {
        bytes, error := encode_archive(items, .ZIP);

        assert(error.kind == .NONE);

        for 0..bytes.count - 46 {
            if memcmp(bytes.data + it, "PK\x01\x02".data, 4) != 0 continue;

            name_length := cast(int) bytes[it + 28];
            name := cast(string) ([] u8).{ name_length, bytes.data + it + 46 };

            if name_length >= 2 && name[0] == #char "l" && name[1] == #char "n" {
                bytes[it + 40] = 0xff;
                bytes[it + 41] = 0xa1;
            }
        }

        archive, failure := read_archive(bytes, .ZIP);

        assert(failure.kind == .NONE, failure.message);

        return archive, bytes;
    }

    zip_symlinks_have_targets_and_extract :: (t: *Test) {
        archive, bytes := zip_links(Archive_Item.[
            .{ name = "a.txt", data = cast([] u8) "hi" },
            .{ name = "ln", data = cast([] u8) "a.txt" },
            .{ name = "ln2", data = cast([] u8) "./././././././././././././././a.txt", method = .DEFLATE },
        ]);

        defer free(bytes.data);
        defer free(*archive);
        expect(archive.entries[1].kind == .SYMLINK && archive.entries[1].link == "a.txt");
        expect(archive.entries[2].kind == .SYMLINK && archive.entries[2].link == "./././././././././././././././a.txt");

        escaping, other := zip_links(Archive_Item.[.{ name = "ln", data = cast([] u8) "../out" }]);

        defer free(other.data);
        defer free(*escaping);
        expect(extract(*escaping, temp_dir(t)).kind == .PATH);

        if !links_can_be_made(t) skip(t, "this user may not create symlinks");

        dest := tprint("%/dest", temp_dir(t));

        require(!Links_Fs.failed(Links_Fs.make_dir(dest)));
        require(extract(*archive, dest).kind == .NONE);

        for path: string.["ln", "ln2"] {
            info, failure := Links_Fs.stat(Links_Fs.join(dest, path), follow_links = false);

            expect(!Links_Fs.failed(failure) && info.kind == .LINK, path);
            text, read_failure := Links_Fs.read_text(Links_Fs.join(dest, path));

            defer free(text);

            expect(!Links_Fs.failed(read_failure) && text == "hi", path);
        }
    } @test

    // As `tar --strip-components` does: a hard link's target names an entry and is stripped, a symlink's is text in the
    // link and is not.
    strip_components_keeps_symlink_targets_as_written :: (t: *Test) {
        if !links_can_be_made(t) skip(t, "this user may not create symlinks");

        dest := temp_dir(t);
        archive, bytes := links_tar(Archive_Item.[
            .{ name = "top/top/a", data = cast([] u8) "kept" },
            .{ name = "top/a", data = cast([] u8) "stripped" },
            .{ name = "top/soft", kind = .SYMLINK, link = "top/a" },
            .{ name = "top/hard", kind = .HARDLINK, link = "top/a" },
        ]);

        defer free(bytes.data);
        defer free(*archive);
        require(extract(*archive, dest, strip_components = 1).kind == .NONE);

        for expected: ([] string).[.["soft", "kept"], .["hard", "stripped"]] {
            text, failure := Links_Fs.read_text(Links_Fs.join(dest, expected[0]));

            defer free(text);

            expect(!Links_Fs.failed(failure) && text == expected[1], tprint("%: %", expected[0], text));
        }
    } @test

    links_in_a_stripped_package :: (t: *Test) {
        if !links_can_be_made(t) skip(t, "this user may not create symlinks");

        dest := temp_dir(t);
        archive, bytes := links_tar(Archive_Item.[
            .{ name = "pkg/lib/real", data = cast([] u8) "lib" },
            .{ name = "pkg/lib/alias", kind = .SYMLINK, link = "real" },
        ]);

        defer free(bytes.data);
        defer free(*archive);
        error := extract(*archive, dest, strip_components = 1);

        require(error.kind == .NONE);
        text, read_failure := Links_Fs.read_text(Links_Fs.join(dest, "lib/alias"));

        defer free(text);

        expect(!Links_Fs.failed(read_failure) && text == "lib");
    } @test
}
