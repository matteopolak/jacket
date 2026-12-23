// test: only(.LINUX,.MACOS)
// A `long double` wider than 8 bytes is bytes of the C size and alignment in records and behind pointers.
// The bindings made for this machine are inserted here and held to the C compiler's sizes and offsets.
// Ours: generator output for `long double`.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

bindings_for :: (triple: string) -> string {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-long-double.h", #filepath));
    if triple array_add(*options.extra_clang_arguments, tprint("--target=%", triple));

    options.add_generator_command = false;
    options.strip_flags = 0;
    builder := B.generate_bindings(options);

    return builder_to_string(*builder);
}

// Without the checks, which are written in a file scope that inserted code cannot open.
declarations :: () -> string {
    text := bindings_for("");
    end := find_index_from_left(text, "#scope_file");

    assert(end >= 0);

    return .{ end, text.data };
}

#insert #run,host declarations();

main :: () {
    using anon_enum;

    assert(size_of(Buffer) == cast(int) BUFFER_SIZE && align_of(Buffer) == cast(int) BUFFER_ALIGN);
    assert(size_of(Member) == cast(int) MEMBER_SIZE);
    assert(offset_of(Member, "value") == cast(int) MEMBER_VALUE);
    assert(offset_of(Member, "after") == cast(int) MEMBER_AFTER);
    assert(size_of(Values) == cast(int) VALUES_SIZE);
    assert(offset_of(Values, "count") == cast(int) VALUES_COUNT);
    assert(offset_of(Values, "next") == cast(int) VALUES_NEXT);

    x86_64 := bindings_for("x86_64-linux-gnu");

    assert(contains(x86_64, "value: [16] u8 #align 16;"), x86_64);
    assert(contains(x86_64, "n: [16] u8 #align 16;"), x86_64);

    i386 := bindings_for("i386-linux-gnu");

    assert(contains(i386, "value: [12] u8 #align 4;"), i386);

    // Where `long double` is a `double`, it stays one.
    windows := bindings_for("x86_64-windows-msvc");

    assert(contains(windows, "value: float64;"), windows);
    print("ok\n");
}
//= exit 0
