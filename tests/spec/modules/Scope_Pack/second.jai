// Second file of Scope_Pack: it sees the module-scope names of module.jai and has file-scope names of its own.
second_reads_module_value :: () -> int {
    return module_only_value + 1;
}

second_file_value :: () -> int {
    return file_only_value;
}

#scope_file

file_only_value :: 30;
