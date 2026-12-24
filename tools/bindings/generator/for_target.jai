// The generator for the declarations of one system. jaibindgen imports it once for each system it can write
// for, since Bindings_Generator takes its target as a module parameter.
//
//     LINUX :: #import,file "for_target.jai"(TARGET = .LINUX);
//     LINUX.run(request);
#module_parameters(TARGET: Operating_System_Tag);

#import "Basic";
#import "String";
#import "File";
#import "Hash_Table";
#import "Extensions/Json";

BINDINGS_OS :: TARGET;

B :: #import "Bindings_Generator"(TARGET_OS = xx TARGET);

#load "engine.jai";

// What one run generates.
Request :: struct @json(default, deny_unknown_fields) {
    // The system the declarations are for, which chose this instance.
    os: string;
    module: Module;
    // The group of declarations to write, or empty for the ones in none.
    group: string;
    // The folders the module's paths start with, as {name, folder}.
    pins: [][2] string;
    // The comment that leads the declarations.
    header: string;
    // The declarations file to write.
    output: string;
    // The C file of wrappers to write, for a module with a `wrapper_prefix`.
    wrappers: string;
    // The C++ file to write that has the library define what its headers define inline, for a C++ library.
    inline_definitions: string;
    // The folders of the target's system headers, in the order clang searches them.
    system_include_paths: [] string;
    // The target and where its system is, as clang takes them.
    clang_arguments: [] string;
}

// Writes the declarations that the request `text`, the contents of `file`, asks for. Ends the program when
// that fails.
run :: (file: string, text: string) {
    request, error := from_json(Request, text);
    if error.kind != .NONE {
        print("%:%:%: % (%)\n", file, error.line, error.column, error.message, error.path);
        exit(2);
    }

    for request.pins add_pin(it[0], it[1]);

    // The macros that name types are part of every library's declarations.
    request.module.type_macros = true;

    generate_module(*request.module, request.group, request.output, request.header, request.wrappers, request.clang_arguments, request.system_include_paths, request.inline_definitions);
}
