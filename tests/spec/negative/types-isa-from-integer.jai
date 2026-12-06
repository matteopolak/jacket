#import "Basic";

Filename :: #type,isa string;
Fully_Pathed :: #type,isa Filename;

main :: () {
    f := cast(Fully_Pathed) 3;
}
