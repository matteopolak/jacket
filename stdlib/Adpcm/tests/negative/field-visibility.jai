// test: compile_fail
A :: #import "Adpcm";

main :: () {
    value := A.nChannels;
}

//= stderr
//| field-visibility.jai:5:16: error[unknown-module-member]: module `Adpcm` has no exported member `nChannels`
//|         value := A.nChannels;
//|                    ^^^^^^^^^
//|
