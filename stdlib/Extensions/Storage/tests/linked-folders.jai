// test: only(.LINUX, .MACOS)
// A save folder, or a folder inside it, that the user replaced with a link (to a synced folder, say)
// stays a link, whatever is saved and deleted under it.
#import "Basic";
Files :: #import "Extensions/File";
Storage :: #import "Extensions/Storage"(NAME = "storage-test-linked-folders");

libc :: #system_library "libc";
setenv :: (name: *u8, value: *u8, overwrite: s32) -> s32 #foreign libc;

main :: () {
    scratch, failure := Files.make_temp_dir("storage-links-");

    assert(!Files.failed(failure), "scratch folder: %", failure);
    defer Files.remove_temp_dir(*scratch);

    // The settings folder is under either of these.
    setenv("HOME", temp_c_string(scratch.path), 1);
    setenv("XDG_CONFIG_HOME", temp_c_string(scratch.path), 1);

    root := copy_string(Files.join(Files.config_directory(), "storage-test-linked-folders"));
    synced := copy_string(Files.join(scratch.path, "synced"));
    other := copy_string(Files.join(scratch.path, "other"));

    assert(!Files.failed(Files.make_dir(Files.parent(root), parents = true)));
    assert(!Files.failed(Files.make_dir(synced)));
    assert(!Files.failed(Files.make_dir(other)));
    assert(!Files.failed(Files.make_link(root, synced)));
    assert(!Files.failed(Files.make_link(Files.join(root, "linked"), other)));

    assert(Storage.save("slot", cast([] u8) "1") == .NONE);
    assert(Storage.save("linked/slot", cast([] u8) "2") == .NONE);
    assert(Storage.delete("linked/slot") == .NONE);
    assert(is_link(Files.join(root, "linked")), "the linked folder inside is gone");

    // What can be loaded is listed, through a link too, and a link to a folder is not a save. A
    // link back to a folder above it is not followed.
    assert(!Files.failed(Files.make_link(Files.join(other, "back"), root)));
    assert(!Files.failed(Files.make_link(Files.join(root, "alias"), Files.join(root, "slot"))));
    assert(!Files.failed(Files.make_link(Files.join(root, "dangling"), Files.join(root, "nowhere"))));
    assert(Storage.save("linked/slot", cast([] u8) "2") == .NONE);
    expect_names(.["alias", "linked/slot", "slot"]);
    assert(Storage.delete("linked/slot") == .NONE);
    assert(Storage.delete("alias") == .NONE);

    assert(Storage.delete("linked") == .NOT_FOUND);
    assert(is_link(Files.join(root, "linked")), "delete removed a link to a folder");

    assert(Storage.delete("slot") == .NONE);
    assert(is_link(root), "the linked save folder is gone");
    print("ok\n");
}

expect_names :: (expected: [] string) {
    names, error := Storage.list();
    defer Storage.free_names(names);

    assert(error == .NONE && names.count == expected.count, "listed %", names);

    for names assert(it == expected[it_index], "listed %", names);
}

is_link :: (path: string) -> bool {
    info, failure := Files.stat(path, follow_links = false);

    return !Files.failed(failure) && info.kind == .LINK;
}

//= stdout
//| ok
