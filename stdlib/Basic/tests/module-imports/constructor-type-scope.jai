// A module procedure can return `New` of a struct that only the module's scope names.
#import "Basic";
M :: #import "Record";

main :: () {
    value := M.create();
    assert(value != null && value.value == 0);
    free(value);
}

//= stdout
