// A constant holds or not as the same value would in a variable.
// Ours: that jaic folds a constant condition as it runs one.
#import "Basic";

ZERO :: 0.0;
HALF :: 0.5;
EMPTY :: "";

main :: () {
    yes := true;
    no := false;

    assert(!(yes && 0.0) && !(true && 0.0) && !(no || ZERO) && !(false || ZERO));
    assert((yes && HALF) && (false || HALF));
    assert(!(yes && EMPTY) && !(true && EMPTY) && (true && "a"));

    #if EMPTY assert(false);
    if EMPTY assert(false);

    print("ok\n");
}
