#import "Basic";

Style :: struct {
    count: int;
    color: int;
    width: int;
}

Frame :: struct {
    using style: Style;
    title: string;
}

limit := 10;

Limits :: struct {
    limit: int;
    depth: int;
}

draw :: (count: int, using style: Style) -> int {
    return count + color + width;
}

stack :: (count: int, using frame: Frame) -> int {
    return count + color + width;
}

nest :: (width: int) -> int {
    f: Frame;

    using f;

    return width + color;
}

cap :: (l: Limits) -> int {
    using l;

    return limit + depth;
}

// A global declared in an `#if` is one of the file's.
#if true {
    margin: int;
}

Box :: struct {
    margin: int;
}

boxed :: () -> int {
    b: Box;

    using b;

    return margin;
}

main :: () {
    print("%\n", boxed());
    f: Frame;
    print("%\n", draw(1, f.style) + stack(1, f) + nest(2) + cap(.{ 1, 2 }));
}
