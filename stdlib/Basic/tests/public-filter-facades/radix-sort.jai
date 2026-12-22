#import "Basic";
#import "Extensions/Radix_Sort";
R :: #import "Extensions/Radix_Sort";
Again :: #import "Extensions/Radix_Sort";

main :: () {
    input := u32.[9, 2, 7];
    order := sorted_order(input);

    defer array_free(order);
    assert(order[0] == 1 && order[1] == 2 && order[2] == 0);
    R.sort(input);
    Again.reorder(order, u32.[2, 1, 0]);
    assert(input[0] == 2 && input[2] == 9 && order[0] == 0);
    print("ok\n");
}

//= stdout
//| ok
//= stderr
