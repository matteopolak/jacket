// test: only(.LINUX,.MACOS)
// C and Jai group the operators of an expression differently: in Jai the shifts, `&`, `^` and `|` share one level that binds
// tighter than `*`. A macro gets parentheses where the two differ, so each has the value C gives it.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-macro-precedence.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);

    for expected: string.[
        "OPTION_HEADER :: ONE << 24 | (ONE << 16) | (KIND << 8) | LENGTH;",
        "BARE :: ONE << 24 | TWO;",
        "SHIFT_OF_SUM :: ONE << (TWO + 3);",
        "MASK_OF_SUM :: (LENGTH + 1) & 7 ^ 32;",
        "XOR_OF_AND :: 6 ^ (3 & 5) | 8;",
        "SUM_OF_SHIFTS :: (ONE << 2) + (ONE << 3);",
        "SCALED :: (LENGTH % 4) * 3;",
        "REMAINDER :: LENGTH * 3 % 7;",
        "DIFFERENCE :: LENGTH - 3 - 2;",
        "NESTED :: ONE + (KIND | (ONE << 2));",
        "SAME_LEVEL :: LENGTH << 2 >> 1;",
        "NEGATED :: ~ONE & 0xff | (TWO << 4);",
        "MASK_OF_TEST :: (LENGTH == 10) & ONE;",
        "CHOSEN :: ifx LENGTH > 4 then ONE | (TWO << 2) else 0x0;",
        "CAST_THEN_OR :: 288;",
        "CAST_OF_COMPLEMENT :: 65534;",
    ] assert(contains(text, expected), "missing: %", expected);
}

// Ours: generator output for macro precedence
//= exit 0
