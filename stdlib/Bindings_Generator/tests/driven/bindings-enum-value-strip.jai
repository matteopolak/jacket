// An enum value that does not start with its enum's name still drops the configured `strip_prefixes`.
#import "Basic";
#import "Extensions/Environment";
#import "File";
#import "String";
B :: #import "Bindings_Generator";

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%bindings-enum-value-strip.h", #filepath));
    array_add(*options.strip_prefixes, "Lib");
    defer array_free(options.source_files);
    defer array_free(options.strip_prefixes);
    options.add_generator_command = false;
    path := output_path("developer-tools-enum-value-strip-generated.jai");

    assert(B.generate_bindings(options, path, log_results = false));

    text, ok := read_entire_file(path);

    defer free(text);
    assert(ok);
    assert(contains(text, "Key :: enum"));
    assert(contains(text, "Tab :: cast(u32) (512);") && contains(text, "LibKey_Tab :: Tab;"));
    assert(contains(text, "Mod_Ctrl :: cast(u32) (4096);") && contains(text, "LibMod_Ctrl :: Mod_Ctrl;"));
    assert(contains(text, "Mod_Shift :: cast(u32) (8192);"));
    print("ok\n");
}
