// test: compile_fail
#import "Basic";
H :: #import "Hash";

main :: () {
    assert(H.HASH_INIT == 5381);
}

//= stderr
//| seed-visibility.jai:6:14: error[unknown-module-member]: module `Hash` has no exported member `HASH_INIT`
//|         assert(H.HASH_INIT == 5381);
//|                  ^^^^^^^^^
//| help: `HASH_INIT` is declared in `Hash` but is not exported: it is private to the module
//|
