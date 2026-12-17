#import "Basic";

check_it :: (v: s64) {
    assert(v > 0, "v must be positive, got %", v);
}

#run check_it(-5);

main :: () {}
