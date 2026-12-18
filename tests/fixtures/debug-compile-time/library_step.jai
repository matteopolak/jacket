#import "Basic";
#import "Shapes";

run_double :: () -> s64 {
    value := double(21);
    return value;
}

TOTAL :: #run run_double();

main :: () {
    print("%\n", TOTAL);
}
