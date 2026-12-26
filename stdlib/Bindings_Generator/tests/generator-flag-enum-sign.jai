// test: only(.LINUX,.MACOS)
// A flags enum is written with an unsigned type of the size the compiler gave it, so it is the same type on a system whose
// compiler makes C enums signed. An enum that is not flags keeps the compiler's type.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

// A visitor runs after the headers are read, and may be what marks an enum as flags.
mark_marked :: (declaration: *B.Declaration, parent: *B.Declaration) -> B.Declaration_Visit_Result {
    if declaration.kind == .ENUM && declaration.name == "marked" {
        enumeration := cast(*B.Enum) declaration;
        enumeration.flags |= .IS_ENUM_FLAGS;
    }

    return .RECURSE;
}

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-flag-enum-sign.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.bit_enums_are_flags = true;
    options.enum_values_as_constants = true;
    options.visitor = mark_marked;
    array_add(*options.typed_enum_constants, "win_flags");
    defer array_free(options.typed_enum_constants);
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "win_flags :: enum_flags u32 {"), "flags of a signed type are unsigned");
    assert(contains(text, "win_high :: enum_flags u32 {"), "a flag in the top bit keeps the enum flags");
    assert(contains(text, " TOP :: cast(u32) (0x80000000);"), "and is written as its bits");
    assert(contains(text, "operator & :: inline (a: u32, b: win_flags) -> u32"), "an integer of the unsigned type combines with them");
    assert(contains(text, "marked :: enum_flags u32 {"), "so are flags that a visitor marks");
    assert(contains(text, "win_mode :: enum s32 {"), "an enum that is not flags keeps the compiler's type");
}

// Ours: generator output for flags enums of a signed type
//= exit 0
