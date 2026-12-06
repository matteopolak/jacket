#import "Basic";

main :: () {
    local := 5;
    twice :: #run local * 2;
    print("%\n", twice);
}
