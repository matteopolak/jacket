// test: compile_fail
// An import argument that names no parameter of the module is rejected.
M :: #import "no-parameter-module"(EXTRA = true);

main :: () {
    _ := M.touch();
}
