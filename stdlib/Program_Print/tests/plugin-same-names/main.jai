// Ours: two files of one name are written to two outputs, neither over the other.
#import "Basic";
#import "String";
C :: #import "Compiler";
P :: #import "Program_Print";
F :: #import "File";
U :: #import "File_Utilities";

#run,host {
    w := C.compiler_create_workspace("print contract");
    options := C.get_build_options(w);
    options.output_type = .NO_OUTPUT;
    C.set_build_options(options, w);
    C.add_build_file("inspected.jai", w);
    plugin := P.get_plugin();
    plugin.workspace = w;
    C.compiler_begin_intercept(w);
    // The plugin writes pp_<file>.txt for every loaded file, so the test removes each of them.
    loaded: [..] string;

    while true {
        message := C.compiler_wait_for_message();

        assert(message != null);
        plugin.message(plugin, message);

        if message.kind == .FILE {
            array_add(*loaded, copy_string((cast(*C.Message_File) message).fully_pathed_filename));
        }

        if message.kind == .COMPLETE {
            assert((cast(*C.Message_Complete) message).error_code == .NONE);
            break;
        }
    }

    plugin.finish(plugin);

    first, first_read := F.read_entire_file("pp_same.txt");
    second, second_read := F.read_entire_file("pp_same_2.txt");

    assert(first_read && second_read);

    // Which file is written first is up to the compiler; each output holds one of them.
    assert(contains(first, "first_value") != contains(second, "first_value"));
    assert(contains(first, "second_value") != contains(second, "second_value"));

    for loaded {
        output := sprint("pp_%.txt", C.get_basename_and_path(it));

        F.file_delete(output);
        free(output);

        // Files that share a name were written to numbered outputs.
        number := 2;

        while true {
            numbered := sprint("pp_%_%.txt", C.get_basename_and_path(it), number);

            defer free(numbered);

            if !U.file_exists(numbered) break;

            F.file_delete(numbered);
            number += 1;
        }

        free(it);
    }

    array_free(loaded);
    C.compiler_end_intercept(w);
}

main :: () {
    print("ok\n");
}

//= stdout
//| ok
