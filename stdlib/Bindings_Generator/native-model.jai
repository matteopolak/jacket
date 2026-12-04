// Library symbol records. The libclang types are generated into native-parser-model.jai and
// native-extended-model.jai.

#scope_module

// The symbols a library exports on one platform.
Library_Symbols :: struct {
    os: Operating_System_Tag;
    cpu: CPU_Tag;
    full_path: string;
    symbol_names: [] string;
}
