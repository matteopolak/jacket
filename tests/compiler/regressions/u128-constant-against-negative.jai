// A `u128` constant is above every negative number, as constants of the narrower unsigned types are.
#import "Basic";

FIVE: u128 : 5;

main :: () {
    assert(FIVE > -1 && -1 < FIVE);
    assert(FIVE >= -1 && !(FIVE <= -1));
    assert(FIVE != -1);

    assert(cast(u64) 5 > -1);

    // A signed one orders as numbers do.
    assert(cast(s128) -5 < -1);

    print("ok\n");
}

// Ours: checks our own constant folding
