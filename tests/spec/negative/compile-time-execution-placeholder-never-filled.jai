// A value expected from a metaprogram that never supplies it is an error.
#import "Basic";

#placeholder WIDTH;

DOUBLE :: #run WIDTH * 2;

main :: () {
    print("%\n", DOUBLE);
}
