// Writes the bindings of `bindings-vector-values.hpp` and the C++ unit that wraps what passes a vector.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    args := get_command_line_arguments();

    defer array_free(args);
    assert(args.count == 3, "supply a private output directory and the fixtures' directory");
    options: B.Generate_Bindings_Options;

    header := tprint("%/bindings-vector-values.hpp", args[2]);

    array_add(*options.source_files, header);
    array_add(*options.extra_clang_arguments, "-x", "c++");
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.inline_definitions_name = "jai_vector_values_inline_definitions";
    // The library is built after its own wrapper unit, so no symbol can be looked up yet: every function is in it.
    library := B.Library_Info.{ identifier = "libvectorvalues" };

    options.visitor_data = *library;
    options.visitor_with_data = (declaration: *B.Declaration, _parent: *B.Declaration, data: *void) -> B.Declaration_Visit_Result {
        if declaration.kind == .FUNCTION && !declaration.library declaration.library = cast(*B.Library_Info) data;

        return .RECURSE;
    };

    options.footer = tprint("\n#scope_file\nlibvectorvalues :: #library \"%/libvectorvalues\";\n", args[1]);

    assert(B.generate_bindings(options, tprint("%/vector_values_declarations.jai", args[1])));
    options.header = tprint("#include \"%\"\n", header);
    options.footer = "";
    assert(B.generate_inline_definitions(options, tprint("%/vector_values_inline.cpp", args[1])));
    print("ok\n");
}
