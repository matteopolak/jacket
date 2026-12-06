#import "Basic";

main :: () {
    local := 5;

    add_local :: inline (x: int) -> int {
        return x + local;
    }

    print("%\n", add_local(1));
}
