// test: only(.LINUX,.MACOS)
// A namespace that stands for a C library is written at file scope under the C names, without the C++ in it.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-c-api-namespaces.hpp", #filepath));
    array_add(*options.extra_clang_arguments, "-x", "c++", "-std=c++17");
    array_add(*options.namespace_prefixes, .["GPU", "GPU"]);
    defer array_free(options.source_files);
    defer array_free(options.extra_clang_arguments);
    defer array_free(options.namespace_prefixes);
    library := B.Library_Info.{ identifier = "gpu", is_system_library = true };

    options.visitor_with_data = use_library;
    options.visitor_data = *library;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.generate_library_declarations = false;
    options.add_generator_command = false;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "GPUFormat :: enum s64 {"), "an enum has the C name");
    assert(contains(text, "Unknown :: cast(s64) (-1);"), "a value keeps its sign");
    assert(contains(text, "GPUUsage :: enum u64 {") && contains(text, "GPUUsageRead"), "an unnamed enum has the name of its typedef");
    assert(contains(text, "GPUSize :: struct {"), "a record has the C name");
    assert(contains(text, "GPULargest: u64 : cast(u64) (0xffffffffffffffff);"), "a static_cast is a constant");
    assert(contains(text, "GPULargestInC: u64 : cast(u64) ((cast(u64) (0xffffffffffffffff)));"), "a C cast of a negative number has the value the cast gives it");
    assert(contains(text, "GPUStart :: (size: GPUSize, usage: GPUUsage) -> s32 #c_call #foreign gpu;"), "a function has the C name and types");
    assert(contains(text, "GPUVersionName: *u8"), "a variable has the C name");

    for ([2] string).[.["GPUStart ::", "a function"], .["GPUVersionName:", "a variable"]] {
        first := find_index_from_left(text, it[0]);
        assert(find_index_from_left(text, it[0], start_index = first + 1) < 0, "% declared again outside the namespace is written once", it[1]);
    }

    assert(!contains(text, "Make"), "a C++ function of a record is left out");
    assert(!contains(text, "Later") && !contains(text, "Work"), "std::function is left out");
}

use_library :: (decl: *B.Declaration, parent: *B.Declaration, data: *void) -> B.Declaration_Visit_Result {
    if decl.kind == .FUNCTION && !decl.library decl.library = cast(*B.Library_Info) data;

    return .RECURSE;
}

// Ours: generator output for a namespace that restates a C library
//= exit 0
