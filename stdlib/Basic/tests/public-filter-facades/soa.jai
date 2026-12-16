#import "Basic";
#import "Soa";
S :: #import "Soa";
Again :: #import "Soa";

Item :: struct {
    x: s32;
    y: float;
}

main :: () {
    values: Soa(Item, 2);
    values.x[0] = 3;
    values.y[0] = 5;
    values.x[1] = 7;
    values.y[1] = 11;

    for value, index: values {
        if index == 0 assert(value.x == 3 && value.y == 5);
        else assert(value.x == 7 && value.y == 11);
    }

    assert(type_info(S.Soa(Item, 2)) == type_info(Again.Soa(Item, 2)));
    print("ok\n");
}

//= stdout
//| ok
//= stderr
