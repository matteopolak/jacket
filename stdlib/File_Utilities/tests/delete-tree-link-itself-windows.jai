// test: only(.WINDOWS) timeout(60)
// `delete_directory_tree` removes a junction, and leaves what it points to, however the junction's name is spelled.
// Ours: found by review of the module.
#import "Basic";
F :: #import "File";
Files :: #import "Extensions/File";
U :: #import "File_Utilities";
P :: #import "Process";

main :: () {
    base := Files.temp_root();
    root := tprint("%/jai-delete-junction", base);

    U.delete_directory_tree(root);
    assert(F.make_directory_if_it_does_not_exist(tprint("%/keep", root), recursive = true));
    assert(F.write_entire_file(tprint("%/keep/precious", root), "stay"));

    for spelled: string.["link", "LINK", "link\\", "Link/"] {
        link := tprint("%/link", root);
        result := P.run_command("cmd.exe", "/c", "mklink", "/J", windows_path(link), windows_path(tprint("%/keep", root)), capture_and_return_output = true);

        assert(result.exit_code == 0, "mklink failed");
        assert(U.delete_directory_tree(tprint("%/%", root, spelled)), "%", spelled);
        assert(!U.file_exists(link), "%", spelled);
        assert(U.file_exists(tprint("%/keep/precious", root)), "%: the target was emptied", spelled);
    }

    assert(U.delete_directory_tree(root));
    print("ok\n");
}

windows_path :: (path: string) -> string {
    text := copy_temporary_string(path);

    for *text if it.* == #char "/" it.* = #char "\\";

    return text;
}

//= stdout
//| ok
