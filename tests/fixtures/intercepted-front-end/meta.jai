// Builds `main.jai` in a workspace of its own and intercepts it without reading any message but
// the phases: no source of this build can read a TYPECHECKED message, so the compiler must not
// export the declarations of the program.
#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    import_path: [..] string;

    array_add(*import_path, ..options.import_path);
    array_add(*import_path, tprint("%/modules", #filepath));
    options.import_path = import_path;
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file(tprint("%/main.jai", #filepath), w);

    while true {
        message := compiler_wait_for_message();

        if message.kind == .COMPLETE break;
    }

    compiler_end_intercept(w);
}

#run build();
