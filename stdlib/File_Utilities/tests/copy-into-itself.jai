// test: only(.LINUX,.MACOS)
// Ours: a copy never copies itself, whatever `\` or link the paths hold, and a link back up is left out.
#import "Basic";
F :: #import "File";
Files :: #import "Extensions/File";
U :: #import "File_Utilities";

main :: () {
    folder := Files.make_temp_dir("jai-copy-into-itself-");

    defer Files.remove_temp_dir(*folder);

    in_folder :: (name: string) -> string #expand {
        return Files.join(`folder.path, name);
    }

    make :: (path: string) {
        assert(!Files.failed(Files.make_dir(path, parents = true)));
        assert(F.write_entire_file(Files.join(path, "file"), "copper"));
    }

    // On these systems `\` is a letter of the name.
    source := in_folder("with\\slash");

    make(source);
    assert(!U.copy_directory(source, Files.join(source, "inside")));
    assert(!U.file_exists(Files.join(source, "inside")));
    assert(U.copy_directory(source, tprint("%\\copy", source)));
    assert(U.file_exists(in_folder("with\\slash\\copy/file")));

    // Links to the folder itself and to the one above are left out.
    looped := in_folder("looped");

    make(looped);
    assert(!Files.failed(Files.make_link(Files.join(looped, "self"), ".")));
    assert(!Files.failed(Files.make_link(Files.join(looped, "inner"), "../other")));
    make(in_folder("other"));
    assert(!Files.failed(Files.make_link(in_folder("other/up"), "../looped")));
    assert(U.copy_directory(looped, in_folder("unlooped")));
    assert(U.file_exists(in_folder("unlooped/file")));
    assert(U.file_exists(in_folder("unlooped/inner/file")));
    assert(!U.file_exists(in_folder("unlooped/self")));
    assert(!U.file_exists(in_folder("unlooped/inner/up")));

    // A link in the source that leads to the folder the copy is in.
    assert(U.copy_directory(looped, in_folder("other/copy")));
    assert(U.file_exists(in_folder("other/copy/inner/file")));
    assert(!U.file_exists(in_folder("other/copy/inner/copy")));

    print("ok\n");
}

//= stdout
//| ok
