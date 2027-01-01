#import "Basic";

lookup :: (key: string) -> int, bool {
    return key.count, key.count > 0;
}

split :: (key: string) -> int, int {
    return key.count, key.count * 2;
}

main :: () {
    // the comment stays
    a, _ := 1, 2;

    print("%\n", a);
    value, _ := lookup("key");

    print("%\n", value);
    low, _ := split("key");

    print("%\n", low);
    first: string;
    first = "x";
    print("%\n", first);

    for 0..2;
    for 0..2 // the comment stays
        ;
}

// Removing the declaration would take the comment inside it along, so `--fix` leaves it.
explained :: () {
    why :=
        // five, not four
        5;
}
