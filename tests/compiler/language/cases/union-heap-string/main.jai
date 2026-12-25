// Ours: a heap string in a union once became a null pointer that kept its count.
#import "Basic";

Either :: union {
    text: string;
    number: s64;
}

make :: () -> Either {
    e: Either;
    e.text = copy_string("hello");
    return e;
}

E :: #run make();

main :: () {
    print("%\n", E.text);
}
