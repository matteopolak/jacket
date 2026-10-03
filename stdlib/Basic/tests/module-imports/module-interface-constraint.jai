// test: compile_fail
// A module parameter that does not satisfy its interface is rejected even when nothing uses it.
Broken :: struct {}

M :: #import "interface-parameter-module"(HOOKS = Broken);

main :: () {
    _ := M.touch();
}
