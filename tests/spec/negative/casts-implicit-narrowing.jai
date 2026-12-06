// A conversion is refused when the target type has too little room.
#import "Basic";

main :: () {
    big: s64 = 70000;
    small: s16 = big;
    print("%\n", small);
}
