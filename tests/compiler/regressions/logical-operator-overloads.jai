// `operator &&` and `operator ||` are called with both operands evaluated. Without one that fits,
// the operators still skip the right operand.
#import "Basic";

Mask :: struct {
    bits: int;
}

operator && :: (a: Mask, b: Mask) -> Mask {
    return .{ a.bits & b.bits };
}

operator || :: (a: Mask, b: int) -> Mask #symmetric {
    return .{ a.bits | b };
}

calls: int;

counted :: (bits: int) -> Mask {
    calls += 1;
    return .{ bits };
}

touched :: () -> bool {
    calls += 1;
    return true;
}

main :: () {
    both := counted(0) && counted(3);

    assert(both.bits == 0 && calls == 2);
    assert((Mask.{ 4 } || 1).bits == 5 && (8 || Mask.{ 1 }).bits == 9);

    calls = 0;
    zero := 0;

    assert(!(zero != 0 && touched()) && (zero == 0 || touched()));
    assert(calls == 0);
    print("ok\n");
}

// Cites: [@jblow-2016-08-23-q-operator-overloading, 0:48:07]
