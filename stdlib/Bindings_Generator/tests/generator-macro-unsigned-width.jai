// test: only(.LINUX,.MACOS)
// An unsigned macro with its C type's top bit set is written with that type, since an untyped constant has no
// width: `0xffffffff` is an `unsigned int`, so a variable it initializes is a `u32` as in C.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-unsigned-width.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "WAIT_FOREVER :: cast(u32) (0xffffffff);"), "a hexadecimal literal beyond int is an unsigned int");
    assert(contains(text, "HIGH_FLAG :: cast(u32) (0x80000000);"), "a U literal with the top bit set is a u32");
    assert(contains(text, "LOW_FLAG :: 0x40000000;"), "a value below the top bit stays untyped");
    assert(contains(text, "DECIMAL_LIMIT :: cast(u32) (0xffffffff);"), "a decimal U literal is a u32");
    assert(contains(text, "SHORT_LIMIT :: cast(u16) (0xffff);"), "a cast to unsigned short is a u16");
    assert(!contains(text, "SIGNED_HIGH :: cast(u"), "a signed value is not written unsigned");
    assert(contains(text, "FLAG_PAIR :: cast(u32) (0xc0000000);"), "an expression of unsigned constants keeps their type");
}

// Ours: generator output for macro unsigned width
//= exit 0
