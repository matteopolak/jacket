get_plugin :: () -> *C.Metaprogram_Plugin {
    instance.handle_one_option = handle_option;
    return *instance;
}

#scope_file
C :: #import "Compiler";

instance: C.Metaprogram_Plugin;

// Takes `-flag` alone and `-pair` with the value after it.
handle_option :: (plugin: *C.Metaprogram_Plugin, options: [] string, cursor: s64) -> s64 {
    if options[cursor] == "-flag" return cursor + 1;
    if options[cursor] == "-pair" && cursor + 1 < options.count return cursor + 2;

    return cursor;
}
