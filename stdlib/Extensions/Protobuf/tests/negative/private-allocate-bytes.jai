// test: compile_fail
// `allocate_bytes` hands out storage the caller must fill before anyone reads it: it is not
// exported, so only the module's own encoder can call it.
#import "Basic";
#import "Extensions/Protobuf";

main :: () {
    bytes := allocate_bytes(4);
}

//= stderr
//| private-allocate-bytes.jai:8:14: error[unknown-identifier]: unknown identifier `allocate_bytes`
//|         bytes := allocate_bytes(4);
//|                  ^^^^^^^^^^^^^^
//|
