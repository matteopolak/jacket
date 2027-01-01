#import "Basic";

lookup :: (key: string) -> int, bool {
    return key.count, key.count > 0;
}

split :: (key: string) -> int, int {
    return key.count, key.count * 2;
}

main :: () {
    leftover := 5;
    noted := 7; // the comment stays
    a, b := 1, 2;

    print("%\n", a);
    value, found := lookup("key");

    print("%\n", value);
    low, high := split("key");

    print("%\n", low);
    first, second: string;
    first = "x";
    print("%\n", first);

    for 0..2 inside: int;
    for 0..2 // the comment stays
        commented: int;
}

// Removing the declaration would take the comment inside it along, so `--fix` leaves it.
explained :: () {
    why :=
        // five, not four
        5;
}
