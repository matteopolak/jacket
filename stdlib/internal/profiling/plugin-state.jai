#scope_module

// What the Iprof metaprogram plugin remembers about the program it instruments.

// Where a zone came from in the source, as the plugin records it.
Instrumented_Zone :: struct {
    name: string;
    load: *Iprof_Compiler.Message_File;
    line: s64;
}

// The text the plugin prints for its command-line options.
PLUGIN_OPTIONS_TEXT :: "Iprof: -csv <filename>, -min_size <integer> (default 30), -modules\n";

// What the plugin keeps while it runs: its options, the code it has added and the nodes it owns.
Profile_Plugin_State :: struct {
    base: Metaprogram_Plugin;
    owner: Allocator;
    csv: string;
    csv_requested: bool;
    minimum: s64 = 30;
    modules: bool;
    active: bool;
    source_added: bool;
    initializer: *Code_Procedure_Body;
    owned_statements: [..][] *Code_Node;
    owned_nodes: [..] *Code_Node;
}

profile_plugin_in_use: bool;

// Whether the code that finishes profiling has been added to the program.
report_code_added := false;

// Releases everything the plugin allocated, and marks the plugin as no longer in use.
plugin_shutdown :: (p: *Metaprogram_Plugin) {
    state := cast(*Profile_Plugin_State) p;

    push_allocator(state.owner);

    for state.owned_statements free(it.data);
    for state.owned_nodes free(it);

    // Arrays and strings that were never filled own no memory.
    if state.owned_nodes.data array_free(state.owned_nodes);
    if state.owned_statements.data array_free(state.owned_statements);
    if state.csv.data free(state.csv);

    // The module's own flag outlives this plugin instance.
    if state.active profile_plugin_in_use = false;

    free(state);
}

// Prints the plugin's options.
plugin_print_options :: (p: *Metaprogram_Plugin) {
    log("%", PLUGIN_OPTIONS_TEXT);
}

#scope_file
#import "Basic";
#import "Compiler";
Iprof_Compiler :: #import "Compiler";
