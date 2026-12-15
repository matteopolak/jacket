#import "Basic";
Math :: #import "Math";

#assert LATE_VALUE == 7;
#poke_name Math late_poked;
#run late_run();

independent :: () -> int {
    return 1;
}

main :: () {
    print("%\n", Math.late_poked(2));
}
