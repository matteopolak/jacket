#import "Basic";

wait_a_while :: () -> s64 {
    print("in the wait\n");
    sleep_milliseconds(1500);
    after := 1;
    return after;
}

WAITED :: #run wait_a_while();

main :: () {}
