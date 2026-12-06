// Fixture for tests/spec/scopes.jai.
#load "second.jai";

exported_answer :: 42;

first_total :: () -> int {
    return module_only_value + second_reads_module_value() + file_only_value;
}

#scope_module

module_only_value :: 100;

#scope_file

file_only_value :: 3;
