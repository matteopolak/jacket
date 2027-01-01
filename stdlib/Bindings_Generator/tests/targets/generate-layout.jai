// Generates the bindings of target-layout.h and keeps the errors the generator logs.
errors: [..] string;

capture :: (text: string, _data: *void, info: Log_Info) {
    if info.common_flags & .ERROR array_add(*errors, copy_string(text));
}

// The generated bindings of target-layout.h for `arguments`, or "" when generation fails.
generate :: (arguments: [] string) -> string {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%target-layout.h", #filepath));
    array_add(*options.system_include_paths, "unused-root");
    array_add(*options.extra_clang_arguments, ..arguments);
    defer array_free(options.source_files);
    defer array_free(options.system_include_paths);
    defer array_free(options.extra_clang_arguments);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    builder, success := B.generate_bindings(options);

    defer free_buffers(*builder);
    if !success return "";

    return builder_to_string(*builder);
}
