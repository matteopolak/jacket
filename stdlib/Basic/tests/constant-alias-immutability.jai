// test: compile_fail
// A constant cannot be declared from a variable, so assigning through it never stores to the variable.
backing: u32 = 11;
Alias :: backing;

main :: () {
    Alias = 13;
}

// Ours: how jaic words a diagnostic
//= stderr
//| constant-alias-immutability.jai:4:10: error[expected-constant-found-variable]: constant declaration needs a constant value, but `backing` is a variable
//|     Alias :: backing;
//|              ^^^^^^^
//|
