// Symbolic and hard links: making them, reading them, and how listings and removal treat them.
#import "Basic";
LinkFs :: #import "Extensions/File";
#import "Extensions/Testing";

#if OS != .WASM {
    links_ok :: (failure: LinkFs.Fs_Failure, location := #caller_location) {
        assert(!LinkFs.failed(failure), "%: %", location.line_number, LinkFs.describe(failure));
    }

    // Windows makes a symbolic link only for a user who has the right to (developer mode or an administrator).
    link_refused :: (failure: LinkFs.Fs_Failure) -> bool {
        if failure.error == .DENIED && OS == .WINDOWS return true;

        links_ok(failure);

        return false;
    }

    link_reads_and_follows :: (t: *Test) {
        folder := LinkFs.make_temp_dir("jai-links-test-");

        defer LinkFs.remove_temp_dir(*folder);

        target := LinkFs.join(folder.path, "target.txt");
        link := LinkFs.join(folder.path, "link");

        // A link may point at nothing yet.
        if link_refused(LinkFs.make_link(link, "target.txt")) skip(t, "this user may not create symlinks");

        assert(!LinkFs.exists(link));
        info, failure := LinkFs.stat(link, follow_links = false);

        links_ok(failure);
        assert(info.kind == .LINK);

        links_ok(LinkFs.write_text(target, "hi"));
        assert(LinkFs.is_file(link));
        text, read_failure := LinkFs.read_text(link);

        links_ok(read_failure);
        assert(text == "hi");
        free(text);

        text, read_failure = LinkFs.read_link(link);
        links_ok(read_failure);
        assert(text == "target.txt", "text: %", text);
        free(text);

        assert(LinkFs.make_link(link, "other").error == .EXISTS);
        assert(LinkFs.make_link("", "x").error == .INVALID);
        assert(LinkFs.make_link(link, "").error == .INVALID);
    } @test

    copy_tree_through_a_link_into_itself :: (t: *Test) {
        folder := LinkFs.make_temp_dir("jai-links-test-");

        defer LinkFs.remove_temp_dir(*folder);

        source := LinkFs.join(folder.path, "source");
        inner := LinkFs.join(source, "inner");

        links_ok(LinkFs.make_dir(inner, parents = true));

        if link_refused(LinkFs.make_link(LinkFs.join(folder.path, "link"), "source")) skip(t, "this user may not create symlinks");

        links_ok(LinkFs.make_link(LinkFs.join(folder.path, "deep"), "source/inner"));

        assert(LinkFs.copy_tree(source, LinkFs.join(folder.path, "link/copy")).error == .INVALID);
        assert(LinkFs.copy_tree(source, LinkFs.join(folder.path, "deep/a/b")).error == .INVALID);
        assert(!LinkFs.exists(LinkFs.join(source, "copy")) && !LinkFs.exists(LinkFs.join(inner, "a")));

        // Beside it through a link is no trouble.
        links_ok(LinkFs.make_dir(LinkFs.join(folder.path, "other")));
        links_ok(LinkFs.make_link(LinkFs.join(folder.path, "aside"), "other"));
        links_ok(LinkFs.copy_tree(source, LinkFs.join(folder.path, "aside/copy")));
        assert(LinkFs.is_directory(LinkFs.join(folder.path, "other/copy/inner")));
    } @test

    read_link_of_other_things :: (t: *Test) {
        folder := LinkFs.make_temp_dir("jai-links-test-");

        defer LinkFs.remove_temp_dir(*folder);

        file := LinkFs.join(folder.path, "a.txt");

        links_ok(LinkFs.write_text(file, "x"));

        text, failure := LinkFs.read_link(file);

        assert(failure.error == .INVALID, "plain file: %", LinkFs.describe(failure));
        free(text);

        text, failure = LinkFs.read_link(LinkFs.join(folder.path, "none"));
        assert(failure.error == .NOT_FOUND);
        free(text);
        _, failure = LinkFs.read_link("");
        assert(failure.error == .INVALID);
    } @test

    listing_and_removal_do_not_follow :: (t: *Test) {
        folder := LinkFs.make_temp_dir("jai-links-test-");

        defer LinkFs.remove_temp_dir(*folder);

        outside := LinkFs.join(folder.path, "outside");

        links_ok(LinkFs.make_dir(LinkFs.join(outside, "inner"), parents = true));
        links_ok(LinkFs.write_text(LinkFs.join(outside, "keep.txt"), "keep"));

        tree := LinkFs.join(folder.path, "tree");

        links_ok(LinkFs.make_dir(tree));

        // An absolute target, so the link works wherever the tree is.
        if link_refused(LinkFs.make_link(LinkFs.join(tree, "to-outside"), outside)) skip(t, "this user may not create symlinks");

        entries, failure, _ := LinkFs.list(tree, .{ recursive = true, include_directories = true });

        links_ok(failure);
        assert(entries.count == 1, "count: %", entries.count);
        assert(entries[0].kind == .LINK);
        LinkFs.free_entries(entries);

        links_ok(LinkFs.remove_tree(tree));
        assert(!LinkFs.exists(tree));
        assert(LinkFs.exists(LinkFs.join(outside, "keep.txt")), "remove_tree went through the link");
    } @test

    hard_links_are_one_file :: (t: *Test) {
        folder := LinkFs.make_temp_dir("jai-links-test-");

        defer LinkFs.remove_temp_dir(*folder);

        a := LinkFs.join(folder.path, "a.txt");
        b := LinkFs.join(folder.path, "b.txt");

        links_ok(LinkFs.write_text(a, "same"));
        links_ok(LinkFs.make_hard_link(a, b));

        same, failure := LinkFs.same_file(a, b);

        links_ok(failure);
        assert(same);

        text, read_failure := LinkFs.read_text(b);

        links_ok(read_failure);
        assert(text == "same");
        free(text);

        assert(LinkFs.make_hard_link(a, b).error == .EXISTS);
        assert(LinkFs.make_hard_link(LinkFs.join(folder.path, "none"), LinkFs.join(folder.path, "c.txt")).error == .NOT_FOUND);
    } @test
}
