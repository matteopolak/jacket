// test: only(.LINUX,.MACOS)
// The complement of an unsigned constant has the value of its C type: `~0U` is 0xffffffff, not -1.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-complement.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "ALL_BITS_32 :: cast(u32) (0xffffffff);"), "~0U keeps its 32-bit value");
    assert(contains(text, "ALL_BITS_64 :: cast(u64) (0xffffffffffffffff);"), "~0ULL keeps its 64-bit value");
    assert(contains(text, "MASK_LOW_BYTE :: cast(u32) (0xffffff00);"), "the complement of 0xffU is 32 bits wide");
    assert(contains(text, "SIGNED_MINUS_ONE :: -1;"), "~0 is the signed -1");
    assert(contains(text, "NOT_SHIFTED_32 :: cast(u32) (0xffffffef);"), "the complement of an unsigned shift is 32 bits wide");
    assert(contains(text, "NOT_SHIFTED_64 :: cast(u64) (0xfffffeffffffffff);"), "the complement of an unsigned long long shift is 64 bits wide");
    assert(contains(text, "NOT_UNION_32 :: cast(u32) (0xfffff000);"), "the complement of a combination of unsigned values is 32 bits wide");
    assert(contains(text, "NOT_PAREN :: cast(u32) (0xffffffef);"), "a parenthesized operand is the same");
    assert(!contains(text, "NOT_SIGNED_SHIFTED :: cast"), "the complement of a signed value needs no width");
}

// Ours: generator output for macro complement
//= exit 0
