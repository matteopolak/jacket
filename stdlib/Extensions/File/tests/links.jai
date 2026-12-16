// Symbolic and hard links: making them, reading them, and how listings and removal treat them.
#import "Basic";
F :: #import "Extensions/File";

#if OS != .WASM {
    check :: (failure: F.Fs_Failure, location := #caller_location) {
        assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
    }

    // Windows may refuse to make a link without the right to; the rest of that test then has nothing to look at.
    can_link :: (failure: F.Fs_Failure) -> bool {
        if failure.error == .DENIED && OS == .WINDOWS return false;

        check(failure);

        return true;
    }

    link_reads_and_follows :: () {
        folder := F.make_temp_dir("jai-links-test-");

        defer F.remove_temp_dir(*folder);

        target := F.join(folder.path, "target.txt");
        link := F.join(folder.path, "link");

        // A link may point at nothing yet.
        if !can_link(F.make_link(link, "target.txt")) return;

        assert(!F.exists(link));
        info, failure := F.stat(link, follow_links = false);

        check(failure);
        assert(info.kind == .LINK);

        check(F.write_text(target, "hi"));
        assert(F.is_file(link));
        text, read_failure := F.read_text(link);

        check(read_failure);
        assert(text == "hi");
        free(text);

        text, read_failure = F.read_link(link);
        check(read_failure);
        assert(text == "target.txt", "text: %", text);
        free(text);

        assert(F.make_link(link, "other").error == .EXISTS);
        assert(F.make_link("", "x").error == .INVALID);
        assert(F.make_link(link, "").error == .INVALID);
    }

    read_link_of_other_things :: () {
        folder := F.make_temp_dir("jai-links-test-");

        defer F.remove_temp_dir(*folder);

        file := F.join(folder.path, "a.txt");

        check(F.write_text(file, "x"));

        text, failure := F.read_link(file);

        assert(failure.error == .INVALID, "plain file: %", F.describe(failure));
        free(text);

        text, failure = F.read_link(F.join(folder.path, "none"));
        assert(failure.error == .NOT_FOUND);
        free(text);
        _, failure = F.read_link("");
        assert(failure.error == .INVALID);
    }

    listing_and_removal_do_not_follow :: () {
        folder := F.make_temp_dir("jai-links-test-");

        defer F.remove_temp_dir(*folder);

        outside := F.join(folder.path, "outside");

        check(F.make_dir(F.join(outside, "inner"), parents = true));
        check(F.write_text(F.join(outside, "keep.txt"), "keep"));

        tree := F.join(folder.path, "tree");

        check(F.make_dir(tree));

        // An absolute target, so the link works wherever the tree is.
        if !can_link(F.make_link(F.join(tree, "to-outside"), outside)) return;

        entries, failure, _ := F.list(tree, .{ recursive = true, include_directories = true });

        check(failure);
        assert(entries.count == 1, "count: %", entries.count);
        assert(entries[0].kind == .LINK);
        F.free_entries(entries);

        check(F.remove_tree(tree));
        assert(!F.exists(tree));
        assert(F.exists(F.join(outside, "keep.txt")), "remove_tree went through the link");
    }

    hard_links_are_one_file :: () {
        folder := F.make_temp_dir("jai-links-test-");

        defer F.remove_temp_dir(*folder);

        a := F.join(folder.path, "a.txt");
        b := F.join(folder.path, "b.txt");

        check(F.write_text(a, "same"));
        check(F.make_hard_link(a, b));

        same, failure := F.same_file(a, b);

        check(failure);
        assert(same);

        text, read_failure := F.read_text(b);

        check(read_failure);
        assert(text == "same");
        free(text);

        assert(F.make_hard_link(a, b).error == .EXISTS);
        assert(F.make_hard_link(F.join(folder.path, "none"), F.join(folder.path, "c.txt")).error == .NOT_FOUND);
    }
}

main :: () {
    #if OS != .WASM {
        link_reads_and_follows();
        read_link_of_other_things();
        listing_and_removal_do_not_follow();
        hard_links_are_one_file();
    }

    print("ok\n");
}

//= stdout
//| ok
