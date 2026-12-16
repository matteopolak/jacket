// test: compile_fail
Basic :: #import "Basic"; // jailint: allow(unused_import) the declaration is part of what the test compiles
Files :: #import "File_Utilities";

Unrelated :: struct {
    low: u64;
    high: s64;
}

consume :: (value: Unrelated) {}

main :: () {
    modification, _, _ := Files.file_modtime_and_size(".");
    consume(modification);
}

//= stderr
//| program-parameter-nominal.jai:14:13: error[call-mismatch]: in call to `consume`: argument of type `Apollo_Time` does not match parameter type `Unrelated`
//|         consume(modification);
//|                 ^^^^^^^^^^^^
//| program-parameter-nominal.jai:10:12: note: `consume` is declared here
//|     consume :: (value: Unrelated) {}
//|                ^^^^^^^^^^^^^^^^^^
//|
