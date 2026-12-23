// `Build_Options.import_path` lists the folders `#import` searches, in order: the `modules` folder next to the main
// file first, the standard library last. A list a build program sets comes back as set.
#import "Basic";
#import "Compiler";
#import "File_Utilities";
#import "String";

#run,host {
    options := get_build_options();
    paths := options.import_path;

    assert(paths.count >= 2, "the import path is empty");
    assert(ends_with(paths[0], "modules"), "the first folder is `modules`: %", paths[0]);
    assert(file_exists(tprint("%/Basic/module.jai", paths[paths.count - 1])), "the last folder is the standard library: %", paths[paths.count - 1]);

    w := compiler_create_workspace("import path");
    other := get_build_options(w);

    assert(other.import_path.count == paths.count);

    added: [..] string;

    array_add(*added, "/added-folder");
    for other.import_path array_add(*added, it);

    other.import_path = added;
    set_build_options(other, w);
    back := get_build_options(w);

    assert(back.import_path.count == paths.count + 1, "got % folders", back.import_path.count);
    assert(back.import_path[0] == "/added-folder");
    assert(back.import_path[1] == paths[0]);
    compiler_destroy_workspace(w);
}

main :: () {
    print("ok\n");
}

// test.interpreter_only: true
// Cites: [@valigo-2026-06-16-power-simplicity-jai, 0:10:42], [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 5:50:08]
