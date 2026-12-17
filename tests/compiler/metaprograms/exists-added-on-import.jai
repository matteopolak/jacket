// A module's `#if #exists(name)` waits for the name a metaprogram adds when it sees the module
// imported, and decides false only once nothing more can arrive.
#import "Basic";
#import "Compiler";

TARGET :: #string JAI
#import "Basic";
Late :: #import "Exists_On_Import";

#run assert(Late.seen);
#run assert(Late.detect());
#run assert(Late.DEFINED == 1);
#run assert(size_of(Late.check_in_struct) == 8);
main :: () {}
JAI

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    array_add(*options.import_path, tprint("%modules", #filepath));
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(TARGET, w);

    added := false;

    while true {
        message := compiler_wait_for_message();

        if message.kind == {
            case .IMPORT;
                import_message := cast(*Message_Import) message;

                if import_message.module_name == "Exists_On_Import" {
                    add_build_string("added_on_import: int;\n", w, import_message);
                    added = true;
                }
            case .COMPLETE;
                assert((cast(*Message_Complete) message).error_code == .NONE);
                break;
        }
    }

    compiler_end_intercept(w);
    assert(added);
    print("ok\n");
}
// Cites: [@onelivesleft/jai-cookbook, compiling/generate_code_for_tags.jai:59]
