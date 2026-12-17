// test: only(.LINUX,.MACOS)
// A record member named as its own enum or typedef is written with a `_` after its name, as `ConfigFlags_: ConfigFlags`;
// a member named as a record or as another type keeps its name.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-member-named-as-type.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.generate_compile_time_struct_checks = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "Mode_: Mode #align 4;"), "a member named as its enum type gets `_`");
    assert(contains(text, "Flags_: Flags;"), "a member named as its typedef gets `_`");
    assert(contains(text, "Vec: [4] u8;"), "a member named as another type keeps its name");
    assert(contains(text, "Inner: Inner;"), "a member named as its record keeps its name");
    assert(contains(text, "offset_of(Holder, \"Mode_\")"), "the checks use the new name");
    assert(!contains(text, "Mode: Mode"), "no member is named as its own type");
}

// Ours: generator output for member named as type
//= exit 0
