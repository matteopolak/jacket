// A call must supply a pointer for a pointer parameter.
#import "Basic";

inc :: (p: *int) {
    p.* += 1;
}

main :: () {
    x := 1;
    inc(x);
}
