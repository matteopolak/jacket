// A module for tests/spec/imports.jai.
#module_parameters (STEP := 1);

count := 0;

bump :: () -> int {
    count += STEP;
    return count;
}

step_value :: () -> int {
    return STEP;
}

// The exported scope is the default; `#load` shares this file's namespace.
#load "counter_part.jai";

exported_after_load :: () -> int {
    return loaded_helper() + file_secret_plus_one();
}

#scope_file

file_secret :: 41;

file_secret_plus_one :: () -> int {
    return file_secret + 1;
}
