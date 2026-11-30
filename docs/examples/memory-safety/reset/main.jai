#import "Basic";

Err :: struct {
    message: string;
}

check :: (n: int) -> Err {
    return .{ message = tprint("bad %", n) };
}

main :: () {
    e := check(3);
    reset_temporary_storage();
    print("%\n", e.message);
}
