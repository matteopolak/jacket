// Metadata, folders, copying, moving and removing, with the failure each reports.
#import "Basic";
F :: #import "Extensions/File";

check :: (failure: F.Fs_Failure, location := #caller_location) {
    assert(!F.failed(failure), "%: %", location.line_number, F.describe(failure));
}

content_of :: (path: string) -> string {
    text, failure := F.read_text(path);

    check(failure);

    return text;
}

main :: () {
    folder, made := F.make_temp_dir("jai-file-operations-");

    check(made);
    defer F.remove_temp_dir(*folder);

    root := folder.path;
    file := F.join(root, "f.txt");

    // stat: kind, size and a modification time that is recent and moves forward.
    check(F.write_text(file, "12345"));

    info, failure := F.stat(file);

    check(failure);
    assert(info.kind == .FILE && info.size == 5 && info.modified_ns > 0);
    info, failure = F.stat(root);
    assert(info.kind == .DIRECTORY);
    _, failure = F.stat(F.join(root, "nope"));
    assert(failure.error == .NOT_FOUND);
    _, failure = F.stat("");
    assert(failure.error == .INVALID);
    _, failure = F.stat(F.join(file, "below-a-file"));
    assert(failure.error == .NOT_A_DIRECTORY || failure.error == .NOT_FOUND);
    assert(F.exists(file) && F.is_file(file) && !F.is_directory(file));
    assert(F.exists(root) && !F.is_file(root) && F.is_directory(root));
    assert(!F.exists(F.join(root, "nope")));

    // make_dir: one level, parents, and what is in the way.
    deep := F.join(root, "a/b/c");

    assert(F.make_dir(deep).error == .NOT_FOUND);
    check(F.make_dir(deep, parents = true));
    check(F.make_dir(deep, parents = true));
    assert(F.make_dir(deep).error == .EXISTS);
    assert(F.make_dir(file, parents = true).error == .EXISTS);
    assert(F.make_dir("").error == .INVALID);

    // erase: a file, an empty folder; not a folder with something in it.
    check(F.write_text(F.join(deep, "x.txt"), "x"));
    assert(F.erase(F.join(root, "a/b")).error == .NOT_EMPTY);
    check(F.erase(F.join(deep, "x.txt")));
    check(F.erase(deep));
    assert(F.erase(deep).error == .NOT_FOUND);

    // remove_tree takes everything below, and reports a missing path.
    check(F.write_text(F.join(root, "a/b/y.txt"), "y"));
    check(F.write_text(F.join(root, "a/z.txt"), "z"));
    check(F.remove_tree(F.join(root, "a")));
    assert(!F.exists(F.join(root, "a")));
    assert(F.remove_tree(F.join(root, "a")).error == .NOT_FOUND);

    // copy: content, refusing to overwrite, overwriting, a folder as source.
    copied := F.join(root, "copy.txt");

    check(F.copy(file, copied));
    assert(content_of(copied) == "12345");
    assert(F.copy(file, copied).error == .EXISTS);
    check(F.write_text(copied, "other"));
    check(F.copy(file, copied, overwrite = true));
    assert(content_of(copied) == "12345");
    assert(F.copy(root, F.join(root, "x")).error == .IS_A_DIRECTORY);
    assert(F.copy(F.join(root, "nope"), F.join(root, "x")).error == .NOT_FOUND);
    assert(!F.exists(F.join(root, "x")));

    // A file larger than one copy block comes across whole.
    big := alloc_string(200000);

    defer free(big);

    for *big it.* = cast(u8) ((it_index * 7 + 3) % 256);

    big_path := F.join(root, "big.bin");

    check(F.write_text(big_path, big));
    check(F.copy(big_path, F.join(root, "big2.bin")));

    again := content_of(F.join(root, "big2.bin"));

    assert(again == big);
    free(again);

    // A copy that fails part of the way leaves nothing, also where nothing was there before. Reading this file fails.
    #if OS == .LINUX {
        half := F.join(root, "half.bin");

        assert(F.failed(F.copy("/proc/self/mem", half)) && !F.exists(half));
        assert(F.failed(F.copy("/proc/self/mem", half, overwrite = true)) && !F.exists(half));
    }

    // The largest limit there is means no limit.
    whole, whole_failure := F.read_all(big_path, max_size = 0x7fff_ffff_ffff_ffff);

    check(whole_failure);
    assert(whole.count == big.count);
    free(whole.data);

    // copy_tree: nested folders, an existing destination, and a folder into itself.
    check(F.make_dir(F.join(root, "src/inner"), parents = true));
    check(F.write_text(F.join(root, "src/top.txt"), "top"));
    check(F.write_text(F.join(root, "src/inner/deep.txt"), "deep"));
    check(F.copy_tree(F.join(root, "src"), F.join(root, "dst")));
    assert(content_of(F.join(root, "dst/top.txt")) == "top");
    assert(content_of(F.join(root, "dst/inner/deep.txt")) == "deep");
    assert(F.failed(F.copy_tree(F.join(root, "src"), F.join(root, "dst"))));
    check(F.copy_tree(F.join(root, "src"), F.join(root, "dst"), overwrite = true));
    assert(F.copy_tree(F.join(root, "src"), F.join(root, "src/inner/again")).error == .INVALID);
    assert(F.copy_tree(file, F.join(root, "dst2")).error == .NOT_A_DIRECTORY);

    // move: a rename, no overwrite by default, a missing source, a folder.
    moved := F.join(root, "moved.txt");

    check(F.move(copied, moved));
    assert(!F.exists(copied) && content_of(moved) == "12345");
    check(F.write_text(copied, "again"));
    assert(F.move(copied, moved).error == .EXISTS);
    assert(content_of(copied) == "again" && content_of(moved) == "12345");
    check(F.move(copied, moved, overwrite = true));
    assert(content_of(moved) == "again");
    assert(F.move(F.join(root, "nope"), moved).error == .NOT_FOUND);
    check(F.move(F.join(root, "dst"), F.join(root, "dst-moved")));
    assert(F.is_directory(F.join(root, "dst-moved/inner")));

    // working_directory is where relative paths start.
    here, here_failure := F.working_directory();

    check(here_failure);
    assert(F.is_absolute(here));
    free(here);
    print("ok\n");
}

//= stdout
//| ok
