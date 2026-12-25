// test: only(.WINDOWS) timeout(60)
// A recursive walk over a junction whose folder is gone visits the rest and succeeds.
// Ours: found by review of the module.
#import "Basic";
F :: #import "File";
Files :: #import "Extensions/File";
U :: #import "File_Utilities";
P :: #import "Process";

seen: int;

count :: (info: *U.File_Visit_Info, data: *void) {
    if info.short_name == "plain" seen += 1;
}

main :: () {
    root := tprint("%/jai-walk-broken", Files.temp_root());

    U.delete_directory_tree(root);
    assert(F.make_directory_if_it_does_not_exist(tprint("%/target", root), recursive = true));
    assert(F.write_entire_file(tprint("%/plain", root), "x"));

    link := tprint("%/broken", root);
    result := P.run_command("cmd.exe", "/c", "mklink", "/J", windows_path(link), windows_path(tprint("%/target", root)), capture_and_return_output = true);

    assert(result.exit_code == 0, "mklink failed");
    assert(F.delete_directory(tprint("%/target", root)));
    assert(U.visit_files(root, true, cast(*void) null, count), "the walk failed");
    assert(seen == 1);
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
