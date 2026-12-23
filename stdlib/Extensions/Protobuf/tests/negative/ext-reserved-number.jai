// test: compile_fail
#import "Basic";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto2'; message B { extensions 19000 to 19999; } extend B { optional int32 x = 19500; }");

main :: () {}

//= stderr
//| $STDLIB/Extensions/Protobuf/Schema/module.jai:101:9: error[metaprogram-report]: invalid or reserved field number
//|     #insert #run,host proto_generate_schema();
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: reported for <text.proto>:1:70
//|
