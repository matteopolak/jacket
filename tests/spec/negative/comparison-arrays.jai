// Arrays are not operands of `==`.
#import "Basic";

main :: () {
    left := int.[1, 2];
    right := int.[1, 2];
    if left == right print("equal\n");
}
