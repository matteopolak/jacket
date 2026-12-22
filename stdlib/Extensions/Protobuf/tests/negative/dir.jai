// test: compile_fail
#import "Basic";
Api :: #import "Extensions/Protobuf/Schema"(DIR = "unused");

main :: () {}

//= stderr
//| $STDLIB/Extensions/Protobuf/Schema/module.jai:102:13: error[metaprogram-report]: cannot read schema directory
//|         #insert #run,host proto_generate_schema();
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: reported for unused:1:1
//|
