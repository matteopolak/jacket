// test: should_fail("invalid user segment handle")
C :: #import "Compiler";

#run C.add_global_data(u8.[1], .USER_SEGMENT, cast(*C.Data_Segment) 42);
main :: () {}

// Cites: [@bhattaraiashish/pixl, modules/Raddbg/module.jai:184]
//= stdout
//= stderr
//= exit 1
