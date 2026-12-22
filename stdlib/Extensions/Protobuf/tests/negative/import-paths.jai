// test: compile_fail
#import "Basic";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto3';", DIR = "unused", IMPORT_PATHS = "unused");

main :: () {}

//= stderr
//| $STDLIB/Extensions/Protobuf/Schema/module.jai:102:13: error[metaprogram-report]: choose exactly one of PATH, TEXT or DIR
//|         #insert #run,host proto_generate_schema();
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: reported for <text.proto>:1:1
//|
