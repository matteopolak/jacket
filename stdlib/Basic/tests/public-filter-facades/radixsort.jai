#import "Basic";
#import "RadixSort";
R :: #import "RadixSort";
Again :: #import "RadixSort";

main :: () {
    input := u32.[9, 2, 7];
    sorter: RadixSort;

    defer free_resources(*sorter);
    sort(*sorter, input);
    assert(rank(*sorter, 0) == 1 && rank(*sorter, 1) == 2 && rank(*sorter, 2) == 0);
    assert(type_info(R.RadixSort) == type_info(Again.RadixSort));
    print("ok\n");
}

//= stdout
//| ok
//= stderr
