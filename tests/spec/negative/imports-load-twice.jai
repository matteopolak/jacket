// One file loads another only once.
#load "../support/imports_loads_again.jai";
#load "../support/imports_loads_again.jai";

program_constant :: 9;

main :: () {
    loaded_answer_again();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "this file already loads `../support/imports_loads_again.jai`"
