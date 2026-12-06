// Fixture for tests/spec/scope-export.jai.
#load "loaded.jai";

public_in_root :: 13;

#scope_file

private_in_root :: 5;

#scope_export

restored :: 6;

over_a :: (x: int) -> int {
    return 1;
}

over_b :: (x: float) -> int {
    return 2;
}

over :: over_a;
over :: over_b;

#scope_module

module_value :: 8;
