// test: compile_fail
#import "Basic";
B :: #import "Basic";

main :: () {
    assert(size_of(B.Buffer) > 0);
}

//= stderr
//| builder-buffer-visibility.jai:6:22: error[unknown-module-member]: module `Basic` has no exported member `Buffer`
//|         assert(size_of(B.Buffer) > 0);
//|                          ^^^^^^
//|
