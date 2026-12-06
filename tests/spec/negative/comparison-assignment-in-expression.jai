// An assignment cannot appear inside an expression.
#import "Basic";

main :: () {
    a := 0;
    if (a = 3) == 3 print("equal\n");
}
