#import "Basic";
C :: #import "Compiler";

#run {
    w := C.compiler_create_workspace("legacy options");
    options := C.get_build_options(w);

    assert(options.optimization_level == .DEBUG);
    assert(options.enable_bytecode_deduplication);

    options.output_type = .NO_OUTPUT;
    options.enable_bytecode_deduplication = false;
    options.optimization_level = .RELEASE;
    folders := options.import_path.count;

    array_add(*options.modules_search_path_array, "legacy-modules/");
    C.set_build_options(options, w);

    got := C.get_build_options(w);

    assert(got.optimization_level == .RELEASE);
    assert(got.llvm_options.bitcode_optimization_setting == .O2);
    assert(got.import_path.count == folders + 1);

    got.optimization_level = .DEBUG;
    C.set_build_options(got, w);
    got = C.get_build_options(w);
    assert(got.optimization_level == .DEBUG);
    assert(got.llvm_options.bitcode_optimization_setting == .O0);

    // Explicit LLVM settings in the same call win over the level.
    got.llvm_options.bitcode_optimization_setting = .O3;
    C.set_build_options(got, w);
    got = C.get_build_options(w);
    assert(got.optimization_level == .RELEASE);
    assert(got.llvm_options.bitcode_optimization_setting == .O3);

    C.set_optimization_level(*got, 0, 0);
    assert(got.llvm_options.bitcode_optimization_setting == .O0);
    assert(got.llvm_options.machine_code_optimization_setting == .NONE);
    assert(got.optimization_level == .DEBUG);
    C.set_optimization_level(*got, 3, 0);
    assert(got.llvm_options.bitcode_optimization_setting == .O3);
    assert(got.llvm_options.machine_code_optimization_setting == .AGGRESSIVE);
    assert(got.optimization_level == .RELEASE);
    C.set_optimization_level(*got, 2, 1);
    assert(got.llvm_options.bitcode_optimization_setting == .OS);
    C.set_optimization_level(*got, 2, 2);
    assert(got.llvm_options.bitcode_optimization_setting == .OZ);
}

main :: () {
    print("ok\n");
}

// Cites: [@kevinw/jai-shooter, first.jai:42]
//= stdout
//| ok
//= stderr
