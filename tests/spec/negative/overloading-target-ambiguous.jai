// Two overloads that fit the target type are ambiguous.
#import "Basic";

over :: (a: $T) {}
over :: (a: s64) {}

main :: () {
    v: (s64) -> void = over;
}
