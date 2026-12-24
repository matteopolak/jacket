// Turns compiler code nodes back into Jai source text.
//
// - [print_expression] writes one expression into a `String_Builder`.
// - [print_declaration] returns a declaration as a string.
// - [get_plugin] is a metaprogram plugin that writes a `pp_<file>.txt` for every file the build loads (`pp_<file>_2.txt` and so on for files of one name).
//
// ```jai
// Compiler :: #import "Compiler";
// left := Compiler.make_integer_literal(-13);
// right := Compiler.make_integer_literal(29);
// sum: Compiler.Code_Binary_Operator;
// sum.kind = .BINARY_OPERATOR;
// sum.operator_type = cast(Compiler.Operator_Type) #char "+";
// sum.left = left;
// sum.right = right;
//
// builder: String_Builder;
// init_string_builder(*builder);
// assert(print_expression(*builder, *sum));
// assert(builder_to_string(*builder) == "(-13 + 29)");
// ```

// Set to false to leave out the bodies of procedures.
// Sources: [@jblow-stream-2023-09-17-delivering-value-people, 0:38:55], [@jblow-stream-2023-08-24-chaice-cream-plus-compiler, 0:09:12]
print_procedure_bodies := true;

// Writes `s` to `builder` as a quoted Jai string literal, escaping quotes, backslashes and control characters.
//
// ```jai
// builder: String_Builder;
// init_string_builder(*builder);
// print_string_literal(*builder, "a\"b");
// assert(builder_to_string(*builder) == "\"a\\\"b\"");
// ```
// Sources: [@etodanik/testicular, run.jai:207]
print_string_literal :: (builder: *Basic.String_Builder, s: string) {
    quoted(builder, s);
}

// Writes `expression` to `builder` as source text. Returns false for a node kind it cannot print, such as inline assembly.
//
// Pass `skip_parens` to leave off the parentheses around a top-level binary operation.
//
// ```jai
// Compiler :: #import "Compiler";
// builder: String_Builder;
// init_string_builder(*builder);
// assert(print_expression(*builder, cast(*Compiler.Code_Node) Compiler.make_integer_literal(7)));
// assert(builder_to_string(*builder) == "7");
// ```
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:43:00], [@ivo-balbaert/the_way_to_jai, examples/26/26.11_code_nodes.jai:10], [@lainlayer/jai-logger, main.jai:38]
print_expression :: (builder: *Basic.String_Builder, expression: *C.Code_Node, skip_parens := false) -> printed: bool {
    return print_node(builder, expression, skip_parens, print_procedure_bodies, 0);
}

// Returns `decl` as source text, or an empty string if it cannot be printed. The caller frees the string.
//
// ```jai
// Compiler :: #import "Compiler";
// decl: Compiler.Code_Declaration;
// decl.kind = .DECLARATION;
// decl.name = "answer";
// decl.flags = .IS_CONSTANT;
// decl.expression = Compiler.make_integer_literal(42);
// assert(print_declaration(*decl) == "answer:: 42");
// ```
// Sources: [@kevinw/peel, modules/JDLL/module.jai:216]
print_declaration :: (decl: *C.Code_Declaration) -> string {
    builder: Basic.String_Builder;

    Basic.init_string_builder(*builder);

    if !declaration(*builder, decl, true, null, true, print_procedure_bodies, 0) {
        Basic.free_buffers(*builder);
        return "";
    }

    result := Basic.builder_to_string(*builder);

    Basic.free_buffers(*builder);

    return result;
}

// Writes `decl` to `builder`. Returns false if it cannot be printed.
//
// `print_using` includes a `using` prefix, `compound` is the multi-name declaration this one belongs to, and `print_type` includes the type.
// Sources: [@kevinw/peel, modules/JDLL/module.jai:216]
print_declaration :: (builder: *Basic.String_Builder, decl: *C.Code_Declaration, print_using := true, compound: *C.Code_Compound_Declaration = null, print_type := true) -> bool {
    return declaration(builder, decl, print_using, compound, print_type, print_procedure_bodies, 0);
}

// Returns a metaprogram plugin that writes the loaded program back out as source, one `pp_<file>.txt` per file. Set its `workspace` and forward each message to its `message` procedure.
//
// ```jai,no_run
// Compiler :: #import "Compiler";
// plugin := get_plugin();
// plugin.workspace = Compiler.compiler_create_workspace("print");
// ```
// Sources: [@valigo-2025-10-22-advanced-jai-metaprogramming, 2:31:54], [@valigo-2025-10-22-advanced-jai-metaprogramming, 3:01:13], [@valigo-2025-10-15-test-runner-from-scratch-advanced, 1:20:47]
get_plugin :: () -> *C.Metaprogram_Plugin {
    plugin.message = program_print_receive_message;
    plugin.finish = program_print_finish;
    return *plugin;
}

// The plugin's message hook: collects each message for the final write.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:42:19], [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 3:49:21], [@jblow-stream-2020-06-22-programming-compiler-stuff, 3:19:25]
program_print_receive_message :: (p: *C.Metaprogram_Plugin, message: *C.Message) {
    collect(message);
}

// The plugin's finish hook: writes the collected files.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:42:23], [@jblow-stream-2021-11-15-high-bitrate-pro-compiler-streamer, 1:18:33], [@jblow-stream-2020-06-22-programming-compiler-stuff, 3:19:25]
program_print_finish :: (p: *C.Metaprogram_Plugin) {
    finish(print_procedure_bodies);
}

#scope_file
C :: #import "Compiler";
Basic :: #import "Basic";
#load "program-print.jai";

plugin: C.Metaprogram_Plugin;
