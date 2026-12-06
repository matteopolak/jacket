// The left-hand side of an assignment must be something that can be assigned to.
#import "Basic";

main :: () {
    a := 1;
    a + 1 = 3;
    print("%\n", a);
}
