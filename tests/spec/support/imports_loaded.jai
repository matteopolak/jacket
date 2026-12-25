// Loaded by tests/spec/imports.jai with `#load`: it shares the loader's namespace.
loaded_answer :: () -> int {
    return program_constant + 1;
}

Shared_Text :: #import "String";
