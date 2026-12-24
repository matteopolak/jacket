// A write that replaces a file goes through symbolic links: the links stay and the file they lead to is replaced.
#import "Basic";
ThroughFs :: #import "Extensions/File";
#import "Extensions/Testing";

#if OS != .WASM {
    through_ok :: (failure: ThroughFs.Fs_Failure, location := #caller_location) {
        assert(!ThroughFs.failed(failure), "%: %", location.line_number, ThroughFs.describe(failure));
    }

    // False when this user may not make links (Windows without developer mode).
    through_link :: (path: string, target: string) -> bool {
        failure := ThroughFs.make_link(path, target);

        if failure.error == .DENIED && OS == .WINDOWS return false;

        through_ok(failure);

        return true;
    }

    expect_through_file :: (path: string, expected: string, location := #caller_location) {
        text, failure := ThroughFs.read_text(path);

        through_ok(failure, location);
        assert(text == expected, "%: % holds '%'", location.line_number, path, text);
        free(text);
    }

    expect_through_link :: (path: string, expected: string, location := #caller_location) {
        target, failure := ThroughFs.read_link(path);

        through_ok(failure, location);
        assert(target == expected, "%: % points at '%'", location.line_number, path, target);
        free(target);
    }

    expect_through_names :: (folder: string, count: int, location := #caller_location) {
        entries, failure, _ := ThroughFs.list(folder, .{ include_directories = true });

        through_ok(failure, location);
        assert(entries.count == count, "%: % entries in %", location.line_number, entries.count, folder);
        ThroughFs.free_entries(entries);
    }

    relative_links_and_chains :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        near := ThroughFs.join(folder.path, "near");
        far := ThroughFs.join(folder.path, "far");

        through_ok(ThroughFs.make_dir(near));
        through_ok(ThroughFs.make_dir(far));

        real := ThroughFs.join(far, "real.txt");
        middle := ThroughFs.join(near, "middle");
        first := ThroughFs.join(folder.path, "first");

        through_ok(ThroughFs.write_text(real, "old"));

        // `first` -> `near/middle` -> `../far/real.txt`, each read from the folder of its link.
        if !through_link(middle, "../far/real.txt") skip(t, "this user may not create symlinks");

        through_link(first, "near/middle");

        through_ok(ThroughFs.write_text(first, "new"));
        expect_through_link(first, "near/middle");
        expect_through_link(middle, "../far/real.txt");
        expect_through_file(real, "new");
        expect_through_names(far, 1);
        expect_through_names(near, 1);
        expect_through_names(folder.path, 3);
    } @test

    absolute_links :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        real := ThroughFs.join(folder.path, "real");
        path := ThroughFs.join(folder.path, "link");

        through_ok(ThroughFs.write_text(real, "old"));
        if !through_link(path, real) skip(t, "this user may not create symlinks");

        through_ok(ThroughFs.write_text(path, "new"));
        expect_through_file(real, "new");

        info, failure := ThroughFs.stat(path, follow_links = false);

        through_ok(failure);
        assert(info.kind == .LINK);
    } @test

    links_through_a_linked_folder :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        deep := ThroughFs.join(folder.path, "a/b");

        through_ok(ThroughFs.make_dir(deep, parents = true));
        through_ok(ThroughFs.write_text(ThroughFs.join(folder.path, "a/real.txt"), "old"));

        // `..` in a link is taken from the folder the link is really in, not from the path used to reach it.
        if !through_link(ThroughFs.join(deep, "up"), "../real.txt") skip(t, "this user may not create symlinks");

        through_link(ThroughFs.join(folder.path, "shortcut"), "a/b");

        through_ok(ThroughFs.write_text(ThroughFs.join(folder.path, "shortcut/up"), "new"));
        expect_through_file(ThroughFs.join(folder.path, "a/real.txt"), "new");
        expect_through_link(ThroughFs.join(deep, "up"), "../real.txt");
        assert(!ThroughFs.exists(ThroughFs.join(folder.path, "real.txt")));
    } @test

    dangling_links_create_their_target :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        path := ThroughFs.join(folder.path, "link");

        if !through_link(path, "later.txt") skip(t, "this user may not create symlinks");

        through_ok(ThroughFs.write_text(path, "made"));
        expect_through_link(path, "later.txt");
        expect_through_file(ThroughFs.join(folder.path, "later.txt"), "made");

        // A target in a folder that does not exist fails as a plain path there would, and the link stays.
        lost := ThroughFs.join(folder.path, "lost");

        through_link(lost, "nowhere/file");

        failure := ThroughFs.write_text(lost, "x");

        assert(failure.error == .NOT_FOUND && failure.path == lost, "%", ThroughFs.describe(failure));
        expect_through_link(lost, "nowhere/file");
        expect_through_names(folder.path, 3);
    } @test

    link_loops_fail :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        a := ThroughFs.join(folder.path, "a");
        b := ThroughFs.join(folder.path, "b");

        if !through_link(a, "b") skip(t, "this user may not create symlinks");

        through_link(b, "a");

        failure := ThroughFs.write_text(a, "x");

        assert(failure.error == .LOOP && failure.path == a, "%", ThroughFs.describe(failure));
        assert(ThroughFs.copy(a, b, overwrite = true).error == .LOOP);
        expect_through_link(a, "b");
        expect_through_link(b, "a");
        expect_through_names(folder.path, 2);
    } @test

    links_to_folders_are_not_replaced :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        inner := ThroughFs.join(folder.path, "inner");
        path := ThroughFs.join(folder.path, "link");

        through_ok(ThroughFs.make_dir(inner));
        if !through_link(path, "inner") skip(t, "this user may not create symlinks");

        assert(ThroughFs.write_text(path, "x").error == .IS_A_DIRECTORY);
        expect_through_link(path, "inner");
    } @test

    copies_over_a_link_write_its_target :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        source := ThroughFs.join(folder.path, "source");
        real := ThroughFs.join(folder.path, "real");
        path := ThroughFs.join(folder.path, "link");

        through_ok(ThroughFs.write_text(source, "copied"));
        through_ok(ThroughFs.write_text(real, "old"));
        if !through_link(path, "real") skip(t, "this user may not create symlinks");

        assert(ThroughFs.copy(source, path).error == .EXISTS);
        through_ok(ThroughFs.copy(source, path, overwrite = true));
        expect_through_link(path, "real");
        expect_through_file(real, "copied");
        expect_through_names(folder.path, 3);
    } @test

    // Copying a tree stays inside the destination: a link in it is replaced, never written through.
    copying_a_tree_does_not_leave_it :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        source := ThroughFs.join(folder.path, "source");
        destination := ThroughFs.join(folder.path, "destination");
        outside := ThroughFs.join(folder.path, "outside");

        through_ok(ThroughFs.make_dir(source));
        through_ok(ThroughFs.make_dir(destination));
        through_ok(ThroughFs.write_text(ThroughFs.join(source, "f"), "new"));
        through_ok(ThroughFs.write_text(ThroughFs.join(source, "g"), "new"));
        through_ok(ThroughFs.write_text(outside, "kept"));

        if !through_link(ThroughFs.join(destination, "f"), "../outside") skip(t, "this user may not create symlinks");

        through_link(ThroughFs.join(destination, "g"), "../missing");

        through_ok(ThroughFs.copy_tree(source, destination, overwrite = true));
        expect_through_file(outside, "kept");
        assert(!ThroughFs.exists(ThroughFs.join(folder.path, "missing")));
        expect_through_file(ThroughFs.join(destination, "f"), "new");
        expect_through_file(ThroughFs.join(destination, "g"), "new");
    } @test

    #if OS != .WINDOWS {
        replacing_a_file_keeps_its_permissions :: (t: *Test) {
            folder := ThroughFs.make_temp_dir("jai-through-");

            defer ThroughFs.remove_temp_dir(*folder);

            real := ThroughFs.join(folder.path, "real");
            path := ThroughFs.join(folder.path, "link");

            through_ok(ThroughFs.write_text(real, "old"));
            through_link(path, "real");

            // Owner only, executable, and read-only: none is what a new file gets.
            for u32.[0x180, 0x1ED, 0x124] {
                through_ok(ThroughFs.set_permissions(real, it));
                through_ok(ThroughFs.write_text(ifx it_index == 1 then real else path, "new"));

                info, failure := ThroughFs.stat(real);

                through_ok(failure);
                assert(info.permissions == it, "%: %", it, info.permissions);
            }
        } @test
    }

    // Moving is a rename: it takes the place of the link.
    moving_over_a_link_replaces_it :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        source := ThroughFs.join(folder.path, "source");
        real := ThroughFs.join(folder.path, "real");
        path := ThroughFs.join(folder.path, "link");

        through_ok(ThroughFs.write_text(source, "moved"));
        through_ok(ThroughFs.write_text(real, "old"));
        if !through_link(path, "real") skip(t, "this user may not create symlinks");

        through_ok(ThroughFs.move(source, path, overwrite = true));
        expect_through_file(real, "old");
        expect_through_file(path, "moved");
    } @test

    // Needs a second volume: `/dev/shm` on Linux, else the drive the test runs on when the temporary folder is on another.
    links_across_volumes :: (t: *Test) {
        folder := ThroughFs.make_temp_dir("jai-through-");

        defer ThroughFs.remove_temp_dir(*folder);

        #if OS == .LINUX other_root := "/dev/shm";
        else other_root := ".";

        other, made := ThroughFs.make_temp_dir("jai-through-", other_root);

        if ThroughFs.failed(made) skip(t, "no second volume here");

        defer ThroughFs.remove_temp_dir(*other);

        probe := ThroughFs.join(folder.path, "probe");

        through_ok(ThroughFs.write_text(probe, "x"));
        if ThroughFs.replace(probe, ThroughFs.join(other.path, "probe")).error != .CROSS_DEVICE skip(t, "no second volume here");

        real := ThroughFs.join(other.path, "real");
        path := ThroughFs.join(folder.path, "link");

        through_ok(ThroughFs.write_text(real, "old"));

        absolute, failure := ThroughFs.absolute(real);

        through_ok(failure);
        if !through_link(path, absolute) skip(t, "this user may not create symlinks");

        through_ok(ThroughFs.write_text(path, "new"));
        expect_through_file(real, "new");

        info, stat_failure := ThroughFs.stat(path, follow_links = false);

        through_ok(stat_failure);
        assert(info.kind == .LINK);
    } @test
}
