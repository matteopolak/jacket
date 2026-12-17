// test: should_fail("alignment must be a positive power of two")
C :: #import "Compiler";

#run C.add_data_segment("invalid", alignment = 3);
main :: () {}

// Ours: jaic's diagnostic for a bad data segment alignment
//= stdout
//= stderr
//= exit 1
