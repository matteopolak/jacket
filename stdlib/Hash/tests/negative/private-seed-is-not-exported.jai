// test: compile_fail
// Expected check failure: HASH_INIT is explicitly file-local in Hash's public spec.
Hash :: #import "Hash";

main :: () {
    private_value := Hash.HASH_INIT;
}

//= stderr
//| private-seed-is-not-exported.jai:6:27: error[unknown-module-member]: module `Hash` has no exported member `HASH_INIT`
//|         private_value := Hash.HASH_INIT;
//|                               ^^^^^^^^^
//| help: `HASH_INIT` is declared in `Hash` but is not exported: it is private to the module
//|
