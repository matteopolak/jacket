// test: only(.LINUX,.MACOS)
// A variadic function with a printf format attribute is bound as `<name>_CFormat`, and `<name>` takes a Jai format
// string and its arguments and passes the text it formats as one `%.*s` argument. A `va_list` form has no wrapper,
// and a variadic function with no format or with a scanf format is bound as it is.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-printf-wrappers.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.generate_library_declarations = false;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);
    text := builder_to_string(*builder);

    defer free(text);
    print("%\n", text);

    expected :: string.[
        "say_CFormat :: (fmt: *u8, varargs_0: ..Any) -> void #c_call #foreign",
        "say :: (fmt: string, __args: ..Any) -> void {\n message := sprint(fmt, ..__args);\n defer free(message);\n say_CFormat(\"%.*s\", cast(s32) message.count, message.data);\n}",
        "label_CFormat :: (id: s32, fmt: *u8, varargs_0: ..Any) -> s32 #c_call #foreign",
        "label :: (id: s32, fmt: string, __args: ..Any) -> s32 {\n message := sprint(fmt, ..__args);\n defer free(message);\n return label_CFormat(id, \"%.*s\", cast(s32) message.count, message.data);\n}",
        "#import \"Basic\";",
    ];

    for expected assert(contains(text, it), "missing:\n%", it);

    assert(!contains(text, "say_list_CFormat"), "a va_list form has no wrapper");
    assert(!contains(text, "pick_CFormat") && !contains(text, "scan_CFormat"), "no format, or a scanf format, is bound as it is");

    options.generate_printf_wrappers = false;
    plain := B.generate_bindings(options);

    defer free_buffers(*plain);
    unwrapped := builder_to_string(*plain);

    defer free(unwrapped);
    assert(!contains(unwrapped, "_CFormat"), "`generate_printf_wrappers` turns the wrappers off");
}

// Ours: generator output for printf wrappers
//= exit 0
