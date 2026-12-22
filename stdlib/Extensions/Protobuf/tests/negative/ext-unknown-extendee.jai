// test: compile_fail
#import "Basic";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto2'; extend Missing { optional int32 x = 100; }");

main :: () {}

//= stderr
//| $STDLIB/Extensions/Protobuf/Schema/module.jai:104:13: error[metaprogram-report]: unknown extendee 'Missing'
//|         #insert #run proto_generate_schema();
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: reported for <text.proto>:1:35
//|
