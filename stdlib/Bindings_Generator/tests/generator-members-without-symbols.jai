// test: only(.LINUX,.MACOS)
// A private method and a pure virtual one get no foreign declaration: a library need not define them. A virtual method is
// still in the vtable, and a pure virtual destructor has a definition.
#import "Basic";
#import "String";
#import "Bindings_Generator"(TARGET_OS = .LINUX);

main :: () {
    options: Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-members-without-symbols.hpp", #filepath));
    for argument: string.["-x", "c++", "-target", "x86_64-unknown-linux-gnu"] array_add(*options.extra_clang_arguments, argument);

    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.visitor = declaration_in_library;
    builder, success := generate_bindings(options);

    assert(success && !builder.failed);
    text := builder_to_string(*builder);

    print("%\n", text);
    for string.["_ZN6CopiedC1Ev", "_ZN6Copied4openEv", "_ZN4Task4doneEv", "_ZN4TaskD1Ev"] assert(contains(text, tprint("\"%\"", it)), "% is bound", it);
    for string.["_ZN6CopiedC1ERKS_", "_ZN6CopiedaSERKS_", "_ZN6Copied6hiddenEv", "_ZN6Copied6secretEv", "_ZN4Task7processEi"] assert(!contains(text, it), "% is not bound", it);

    assert(contains(text, "this.vtable.process(this, count)"));
    assert(contains(text, "step: #type (this: *Copied)"));
}

library: Library_Info;

declaration_in_library :: (declaration: *Declaration, _parent: *Declaration) -> Declaration_Visit_Result {
    library.identifier = "lib";
    if declaration.kind == .FUNCTION && !declaration.library declaration.library = *library;

    return .RECURSE;
}

// Ours: generator output for methods without a symbol
//= exit 0
