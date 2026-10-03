// test: compile_fail
// A constant cannot be declared from a variable, so assigning through it never stores to the variable.
backing: u32 = 11;
Alias :: backing;

main :: () {
    Alias = 13;
}
