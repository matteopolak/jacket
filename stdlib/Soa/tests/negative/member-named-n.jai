// test: compile_fail("Soa cannot store a member named T or N")
#import "Soa";

Item :: struct {
    x: int;
    struct {
        N: int;
    }
}

main :: () {
    items: Soa(Item, 2);
}
