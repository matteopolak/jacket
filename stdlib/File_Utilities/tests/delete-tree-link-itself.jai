// test: only(.LINUX, .MACOS) timeout(60)
// `delete_directory_tree` asks the path itself whether it is a link: a name the parent's listing cannot give, or
// gives differently, must not make it empty what the link points to.
// Ours: found by review of the module.
#import "Basic";
F :: #import "File";
Files :: #import "Extensions/File";
U :: #import "File_Utilities";
P :: #import "POSIX";

main :: () {
    base := Files.temp_root();
    root := tprint("%/jai-delete-link-itself-%", base, P.getpid());

    U.delete_directory_tree(root);
    assert(F.make_directory_if_it_does_not_exist(tprint("%/keep", root), recursive = true));
    assert(F.write_entire_file(tprint("%/keep/precious", root), "stay"));

    // A backslash is an ordinary byte of a name.
    link := tprint("%/a\\b", root);

    symlink_to("keep", link);
    assert(U.delete_directory_tree(link));
    assert(!U.file_exists(link));
    assert(U.file_exists(tprint("%/keep/precious", root)), "the target was emptied");

    // A folder whose name ends in a backslash is not the one without it.
    assert(F.make_directory_if_it_does_not_exist(tprint("%/victim", root)));
    victim := tprint("%/victim\\", root);

    assert(P.mkdir(to_c_string(victim), 0x1ED) == 0);
    assert(U.delete_directory_tree(victim));
    assert(U.file_exists(tprint("%/victim", root)), "another folder was deleted");

    #if OS == .MACOS {
        // The disk matches names without their case, so this is the link.
        symlink_to("keep", tprint("%/cased", root));
        assert(U.delete_directory_tree(tprint("%/CASED", root)));
        assert(U.file_exists(tprint("%/keep/precious", root)), "the target was emptied");
    }

    // A parent that cannot be listed still holds a link that is only removed.
    parent := tprint("%/locked", root);

    assert(F.make_directory_if_it_does_not_exist(parent));
    symlink_to("../keep", tprint("%/link", parent));
    assert(P.chmod(to_c_string(parent), 0xC0 | 0x18 | 0x3) == 0); // -wx-wx-wx

    U.delete_directory_tree(tprint("%/link", parent));
    assert(U.file_exists(tprint("%/keep/precious", root)), "the target was emptied");
    assert(P.chmod(to_c_string(parent), 0x1ED) == 0);

    assert(U.delete_directory_tree(root));
    print("ok\n");
}

symlink_to :: (target: string, link: string) {
    assert(P.symlink(to_c_string(target), to_c_string(link)) == 0);
}

//= stdout
//| ok
