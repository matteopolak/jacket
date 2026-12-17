// test: only(.LINUX,.MACOS)
// With `bind_referenced_system_types`, the system types a written declaration names are written too: records, typedefs, and the chain of typedefs down to a builtin type. System types nothing names stay out.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-referenced-system-types.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.bind_referenced_system_types = true;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);
    assert(contains(text, "ATOM :: u16;"), "a typedef chain is written down to the builtin type");
    assert(contains(text, "HX :: *HX__;"), "the handle typedef is written");
    assert(contains(text, "HX__ :: struct"), "the record the handle points to is written");
    assert(contains(text, "unused: s32"), "the record keeps its members");
    assert(contains(text, "Declared :: struct"), "a record the headers only declare is written as an opaque struct");
    assert(!contains(text, "Unused__"), "a system type nothing names stays out");
    assert(!contains(text, "HUNUSED"), "a system typedef nothing names stays out");
}

// Ours: generator output for referenced system types
//= exit 0
