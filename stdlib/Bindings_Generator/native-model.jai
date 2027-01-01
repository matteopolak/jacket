// Library symbol records. The libclang types are generated into internal/bindings/clang-c.

#scope_module

// The symbols a library exports on one platform.
Library_Symbols :: struct {
    os: Operating_System_Tag;
    cpu: CPU_Tag;
    full_path: string;
    symbol_names: [] string;
}
