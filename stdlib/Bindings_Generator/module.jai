// Generates Jai declarations for C and C++ headers, parsed with libclang.
//
// Fill a [Generate_Bindings_Options] with the headers in `source_files`, the include paths and the
// libraries to bind against, then call [generate_bindings]: one overload returns the text in a
// `String_Builder`, the other writes it to a file. Both return false when generation fails.
// `generate_bridge` writes C-linkage C++ adapter source for the bound functions instead; compiling
// and linking it is up to the caller.
//
// ```jai,only(linux, macos, windows) no_run
// options: Generate_Bindings_Options;
// array_add(*options.source_files, "mylib.h");
// array_add(*options.libraries, .{ filename = "mylib" });
// if !generate_bindings(options, "mylib.jai") exit(1);
// ```

#module_parameters(
    // The operating system the generated bindings are for.
    TARGET_OS: type_of(OS) = xx OS
);

#scope_module

Notes :: #import "internal/bindings-comment";

#load "../internal/developer-tools/generator-active-state.jai";

#load "active-context.jai";

// Set to print debugging information while generating.
DO_DEBUG :: false;
// Set to print the alignment calculations of structs.
DEBUG_ALIGNMENT :: false;
// Set to print the layout calculations of bitfields.
DEBUG_BITFIELDS :: false;
// The major version of libclang that the generator is written for.
LIBCLANG_VERSION :: 21;
// The text of one level of indentation in the output.
TAB_STRING :: " ";

// A procedure that visits a declaration and its parent and says how to go on.
Declaration_Visitor :: #type (decl: *Declaration, parent_decl: *Declaration) -> Declaration_Visit_Result;
// A procedure that visits a declaration and its parent, with the `user_data` the caller passed, and
// says how to go on.
Declaration_Visitor_With_Data :: #type (decl: *Declaration, parent_decl: *Declaration, user_data: *void) -> Declaration_Visit_Result;
// A procedure that says whether `argument` of `function` may be left out, with the `user_data` the caller passed.
Optional_Argument_Func :: #type (function: *Declaration, argument: *Declaration, user_data: *void) -> bool;
// A procedure that returns the arguments of a function to print, for the given `mode`.
Get_Function_Arguments_For_Printing_Func :: #type (func: *Function, type: *Function_Type, mode: Arg_Print_Mode) -> [] *Declaration;

#load "model-flags.jai";
#load "native-model.jai";
#load "native-parser-model.jai";
#load "native-parser-api.jai";
#load "native-extended-model.jai";
#load "native-extended-api.jai";
#load "type-model.jai";
#load "declaration-model.jai";
#load "model-helpers.jai";
#load "generation-options.jai";
#load "naming-helpers.jai";
#load "modifiers.jai";
#load "compatibility-names.jai";
#load "compatibility-tokens.jai";
#load "platform-helpers.jai";
#load "emission-helpers.jai";
#load "../internal/developer-tools/bindings-driver.jai";
#load "../internal/developer-tools/binding-literals.jai";
#load "../internal/developer-tools/binding-tree.jai";
#load "../internal/developer-tools/binding-native-options.jai";
#load "../internal/developer-tools/cpp-fragments.jai";
#load "../internal/developer-tools/binding-type-emission.jai";
#load "value-emission.jai";
#load "macro-expressions.jai";
#load "generator-run.jai";
#load "../internal/developer-tools/binding-cursor-source.jai";
#load "../internal/developer-tools/binding-type-queries.jai";
#load "../internal/developer-tools/binding-expression-normalization.jai";
#load "../internal/developer-tools/binding-declaration-visitors.jai";
#load "../internal/developer-tools/binding-model-properties.jai";
#load "../internal/developer-tools/binding-native-properties.jai";
#load "../internal/developer-tools/generator-function-macros.jai";
#load "../internal/developer-tools/generator-printf-format.jai";
