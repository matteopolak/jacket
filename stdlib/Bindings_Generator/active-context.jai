// One shared context module across TARGET_OS instances; no shadow model.
#scope_module
Generator_Context :: #import "internal/developer-tools/generator-session";

// Declared here, where `Generator` is visible, and by one instance only: the host's, which the shared context module
// imports. `TARGET_OS == OS` would not tell, since an import that names the host's `TARGET_OS` is an instance of its own.
#if Generate_Bindings_Options == Generator_Context.Host_Options {
    #add_context generator: *Generator;
}
