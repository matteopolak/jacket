// Functions whose symbols were once named by their number: instances, overloads, local
// procedures of the same name, and a procedure value.
#import "Basic";

twice :: (x: $T) -> T {
    return x + x;
}

Box :: struct(T: Type) {
    v: T;
}

get :: (b: Box($T)) -> T {
    return b.v;
}

show :: (x: int) {
    print("int %\n", x);
}

show :: (x: float) {
    print("float %\n", x);
}

first :: () -> int {
    helper :: () -> int {
        return 1;
    }

    return helper();
}

second :: () -> int {
    helper :: () -> int {
        return 2;
    }

    return helper();
}

// Two tables alike in all of their content that point at strings: only their users tell them apart.
names_a :: () -> int {
    names := string.["red", "green"];

    return names.count;
}

names_b :: () -> int {
    names := string.["red", "green"];

    return names.count + 1;
}

main :: () {
    x: Box(int);
    x.v = 4;
    y: Box(float);
    y.v = 1.5;
    show(twice(3));
    show(twice(2.5));
    show(get(x));
    show(get(y));
    show(first() + second());
    show(names_a() + names_b());
    f := first;

    show(f());
}
