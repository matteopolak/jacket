// test: compile_fail
#import "Basic";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "edition=\"2025\";");

main :: () {}

//= stderr
//| $STDLIB/Extensions/Protobuf/Schema/module.jai:104:13: error[metaprogram-report]: supported editions are 2023 and 2024
//|         #insert #run proto_generate_schema();
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| note: reported for <text.proto>:1:9
//|
