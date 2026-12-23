// test: compile_fail
#import "Basic";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto2'; message B { extensions 100 to 110; } extend B { optional int32 x = 111; }");

main :: () {}

//= stderr
//| $STDLIB/Extensions/Protobuf/Schema/module.jai:101:9: error[metaprogram-report]: field number 111 is not in an extension range of 'B'
//|     #insert #run,host proto_generate_schema();
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: reported for <text.proto>:1:66
//|
