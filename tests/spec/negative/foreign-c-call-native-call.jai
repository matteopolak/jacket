#import "Basic";

native :: () {
    print("native\n");
}

from_c :: () #c_call {
    native();
}

main :: () {
    from_c();
}
