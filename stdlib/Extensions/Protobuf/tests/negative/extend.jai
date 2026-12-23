// test: compile_fail
#import "Basic";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "edition='2023'; message M { int32 x=1 [features.field_presence=BAD]; }");

main :: () {}

//= stderr
//| $STDLIB/Extensions/Protobuf/Schema/module.jai:101:9: error[metaprogram-report]: invalid value for 'features.field_presence'
//|     #insert #run,host proto_generate_schema();
//|             ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: reported for <text.proto>:1:64
//|
