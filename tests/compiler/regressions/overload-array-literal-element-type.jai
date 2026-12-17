// An array literal argument `.[value]` picks the overload whose element type its values convert to,
// not an error for being ambiguous between slice overloads of different element types.
#import "Basic";

Image :: struct {
    id: int;
}

Buffer :: struct {
    id: int;
}

total :: (items: [] Image) -> int {
    return 100 + items.count;
}

total :: (items: [] Buffer) -> int {
    return 200 + items.count;
}

name_of :: (names: [] string) -> int {
    return names.count;
}

name_of :: (numbers: [] int) -> int {
    return 10 * numbers.count;
}

main :: () {
    image: Image;
    buffer: Buffer;

    print("% % % % % %\n", total(.[image]), total(.[buffer]), total(.[image, image]), total(.[buffer, buffer, buffer]), name_of(.["a", "b"]), name_of(.[1, 2, 3]));
    assert(total(.[image]) == 101);
    assert(total(.[buffer]) == 201);
    assert(total(.[image, image]) == 102);
    assert(total(.[buffer, buffer, buffer]) == 203);
    assert(name_of(.["a", "b"]) == 2);
    assert(name_of(.[1, 2, 3]) == 30);
}
// Cites: [@jblow-stream-2021-11-01-delivering-value-people-also-tea, 2:24:11], [@jblow-stream-2022-01-01-making-value-people, 3:10:40]
