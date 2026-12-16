#import "Basic";

describe :: (n: int) -> string {
    return "int";
}

describe :: (s: string) -> string {
    return "string";
}

main :: () {
    print("%\n", describe(1.5));
}

// test.mode: "check-fail"
// test.diagnostic_contains: "no overload of `describe` matches these arguments"
