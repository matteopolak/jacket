// test: only(.LINUX,.MACOS)
// A declaration whose name a macro joins from parts is located where the macro is used, so a visitor that leaves out the
// declarations of a header finds it there.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-pasted-name.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.visitor = locate;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    assert(located, "the struct of the handle is visited");
}

located := false;

locate :: (decl: *B.Declaration, parent: *B.Declaration) -> B.Declaration_Visit_Result {
    if decl.name == "Device_T" {
        assert(decl.location.file && contains(B.to_string(decl.location), "generator-pasted-name.h"), "the struct is in the header");
        assert(decl.location.line == 4, "at the line that names it, not %", decl.location.line);
        located = true;
    }

    return .RECURSE;
}

// Ours: generator output for names joined by a macro
//= exit 0
