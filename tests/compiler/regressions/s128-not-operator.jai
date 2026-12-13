// `!t` tests an `S128` (and so an `Apollo_Time`) for zero, as public code reads a time that was
// never set: fda0/Treasure, src/baker/baker_main.jai:251 (`if !B.init_time`).
#import "Basic";

main :: () {
    unset: Apollo_Time;

    assert(!unset);

    low := S128.{ low = 1 };
    high := S128.{ high = -1 };

    assert(!(!low) && !(!high));

    started := current_time_monotonic();
    if !started assert(false, "a monotonic time read as zero");

    print("ok\n");
}
