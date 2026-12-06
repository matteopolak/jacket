// A constant's value cannot be altered after its declaration.
#import "Basic";

LIMIT :: 4;

main :: () {
    LIMIT += 1;
    print("%\n", LIMIT);
}
