// `import_path` is a resizable array, so build scripts add folders to it directly.
#import "Basic";
#import "String";
C :: #import "Compiler";

#run {
    w := C.compiler_create_workspace("import path");
    options := C.get_build_options(w);
    folders := options.import_path.count;

    assert(folders > 0);
    array_add(*options.import_path, "added-modules/");
    array_add(*options.import_path, "more-modules");
    options.output_type = .NO_OUTPUT;
    C.set_build_options(options, w);

    got := C.get_build_options(w);

    assert(got.import_path.count == folders + 2);

    found := false;
    for got.import_path if ends_with(it, "added-modules") || ends_with(it, "added-modules/") found = true;

    assert(found);

    // The copy it returns grows like any other array.
    array_add(*got.import_path, "third/");
    assert(got.import_path.count == folders + 3);
    assert(got.import_path[0] == options.import_path[0]);
}

main :: () {
    print("ok\n");
}

// Ours: jaic's import path record
//= stdout
//| ok
//= stderr
