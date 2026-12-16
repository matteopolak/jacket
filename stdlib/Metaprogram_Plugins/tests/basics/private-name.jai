// test: compile_fail
#import "Metaprogram_Plugins";

main :: () {
    value := initialization_requested;
}

//= stderr
//| private-name.jai:5:14: error[unknown-identifier]: unknown identifier `initialization_requested`
//|         value := initialization_requested;
//|                  ^^^^^^^^^^^^^^^^^^^^^^^^
//| help: a similar name exists: `initialize_requested`
//|
