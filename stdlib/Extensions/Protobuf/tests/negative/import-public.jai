// test: compile_fail
#import "Basic";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto3'; import public \"other.proto\";");

main :: () {}

//= stderr
//| $STDLIB/Extensions/Protobuf/Schema/module.jai:101:9: error[metaprogram-report]: cannot read import 'other.proto'
//|     #insert #run,host proto_generate_schema();
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: reported for <text.proto>:1:18
//|
