// A visitor reads and sets `Typedef.unwrap`, and reads `Struct.Flags.MAY_HAVE_SUBCLASS`.
#import "Basic";
#import "Extensions/Environment";
#import "File";
#import "String";
B :: #import "Bindings_Generator";

saw_plain: bool;
saw_other: bool;
base_flagged: bool;
derived_flagged: bool;
alone_flagged: bool;

inspect :: (decl: *B.Declaration, _parent: *B.Declaration) -> B.Declaration_Visit_Result {
    if decl.kind == .TYPEDEF {
        alias := cast(*B.Typedef) decl;

        // The aliases the generator unwraps by prefix are not in the model; the others start as written.
        assert(decl.name != "tfxU32" && !alias.unwrap);

        if decl.name == "Plain_U32" {
            alias.unwrap = true;
            alias.decl_flags |= .OMIT_FROM_OUTPUT;
            saw_plain = true;
        }

        if decl.name == "Other_U32" saw_other = true;
    }

    if decl.kind == .STRUCT {
        flagged := (cast(*B.Struct) decl).flags & .MAY_HAVE_SUBCLASS != 0;

        if decl.name == "Base" base_flagged = flagged;
        if decl.name == "Derived" derived_flagged = flagged;
        if decl.name == "Alone" alone_flagged = flagged;
    }

    return .RECURSE;
}

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%bindings-typedef-unwrap-subclass.hpp", #filepath));
    array_add(*options.extra_clang_arguments, "-x", "c++", "-std=c++17");
    array_add(*options.typedef_prefixes_to_unwrap, "tfx");
    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);
    defer array_free(options.typedef_prefixes_to_unwrap);
    options.visitor = inspect;
    options.add_generator_command = false;
    path := output_path("developer-tools-typedef-unwrap-subclass-generated.jai");

    assert(B.generate_bindings(options, path, log_results = false));
    assert(saw_plain && saw_other);
    assert(base_flagged && !derived_flagged && !alone_flagged);

    text, ok := read_entire_file(path);

    defer free(text);
    assert(ok);

    // `Plain_U32` is written as its type and left out; `Other_U32` keeps its name.
    assert(contains(text, "plain: u32") && !contains(text, "Plain_U32"));
    assert(contains(text, "other: Other_U32;") && contains(text, "Other_U32 ::"));
    assert(contains(text, "prefixed: u32"));
    print("ok\n");
}
