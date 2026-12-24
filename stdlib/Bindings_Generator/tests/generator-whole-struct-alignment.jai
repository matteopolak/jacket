// test: only(.LINUX,.MACOS)
// A record that C aligns as a whole is aligned as a whole in Jai, where Arm passes it by value as C does, and an alignment on
// a member stays there. The test compiles the records it expects, with the sizes and offsets C gives them.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

RECORDS :: #string END
Whole :: struct #align 16 {
 low: s64;
 high: s64;
}
Member :: struct {
 low: s64 #align 16;
 high: s64;
}
Pair :: struct {
 low: s64 #align 8;
 high: s64;
}
Words :: struct #align 8 {
 low: s32;
 high: s32;
}
Padded :: struct #align 64 {
 tag: u8;
 value: s32;
}
Holder :: struct {
 whole: Whole #align 16;
}
Either :: union #align 16 {
 number: s32;
 text: [20] u8;
}
Packed :: struct #no_padding #align 4 {
 tag: u8;
 value: s32 #align 1;
 rest: s16 #align 1;
 __padding_7: [1] u8;
}
Nameless :: struct #align 16 {
 using anonymous_0: union {
  a: s32 #align 4;
  b: float32;
 };
 c: s32;
}
Outer :: struct {
 first: s32 #align 32;
 inner: struct #align 32 {
  x: s32;
 };
}
Table :: struct {
 visit: (value: Words) -> void #c_call #align 8;
}
END

LAYOUT :: #string END
#assert(size_of(Whole) == 16);
#assert(align_of(Whole) == 16);
#assert(offset_of(Whole, "low") == 0);
#assert(offset_of(Whole, "high") == 8);
#assert(size_of(Member) == 16);
#assert(align_of(Member) == 16);
#assert(offset_of(Member, "low") == 0);
#assert(offset_of(Member, "high") == 8);
#assert(size_of(Pair) == 16);
#assert(align_of(Pair) == 8);
#assert(offset_of(Pair, "low") == 0);
#assert(offset_of(Pair, "high") == 8);
#assert(size_of(Words) == 8);
#assert(align_of(Words) == 8);
#assert(offset_of(Words, "low") == 0);
#assert(offset_of(Words, "high") == 4);
#assert(size_of(Padded) == 64);
#assert(align_of(Padded) == 64);
#assert(offset_of(Padded, "tag") == 0);
#assert(offset_of(Padded, "value") == 4);
#assert(size_of(Holder) == 16);
#assert(align_of(Holder) == 16);
#assert(offset_of(Holder, "whole") == 0);
#assert(size_of(Either) == 32);
#assert(align_of(Either) == 16);
#assert(offset_of(Either, "number") == 0);
#assert(offset_of(Either, "text") == 0);
#assert(size_of(Packed) == 8);
#assert(align_of(Packed) == 4);
#assert(offset_of(Packed, "tag") == 0);
#assert(offset_of(Packed, "value") == 1);
#assert(offset_of(Packed, "rest") == 5);
#assert(offset_of(Packed, "__padding_7") == 7);
#assert(size_of(Nameless) == 16);
#assert(align_of(Nameless) == 16);
#assert(offset_of(Nameless, "c") == 4);
#assert(size_of(Outer) == 64);
#assert(align_of(Outer) == 32);
#assert(offset_of(Outer, "first") == 0);
#assert(offset_of(Outer, "inner") == 32);
#assert(size_of(Table) == 8);
#assert(align_of(Table) == 8);
#assert(offset_of(Table, "visit") == 0);
END

#insert RECORDS;

#insert LAYOUT;

messages: s64;

count_message :: (message: string, data: *void, info: Log_Info) {
    if contains(message, "warning") messages += 1;
}

main :: () {
    for triple: string.["aarch64-linux-gnu", "armv7-linux-gnueabihf", "x86_64-linux-gnu"] {
        options: B.Generate_Bindings_Options;

        array_add(*options.source_files, tprint("%driven/generator-whole-struct-alignment.h", #filepath));
        defer array_free(options.source_files);
        array_add(*options.extra_clang_arguments, "-target", triple);
        defer array_free(options.extra_clang_arguments);
        options.add_generator_command = false;
        options.strip_flags = 0; // Keep the function: no library provides it.
        text: string;

        defer free(text);
        new_context := context;
        new_context.logger = count_message;

        push_context new_context {
            builder := B.generate_bindings(options);

            text = builder_to_string(*builder);
            free_buffers(*builder);
        }

        assert(messages == 0, "%: nothing to warn about", triple);
        assert(contains(text, "take_whole :: (first: s32, value: Whole)"), text);

        // 32-bit Arm has a smaller pointer, and aligns no other of these differently.
        if triple == "armv7-linux-gnueabihf" {
            assert(contains(text, "Words :: struct #align 8 {") && contains(text, "Packed :: struct #no_padding #align 4 {"), text);
            continue;
        }

        assert(contains(text, RECORDS), text);
        assert(contains(text, LAYOUT), text);
    }
}

// Ours: the generator's output for records C aligns as a whole
//= exit 0
