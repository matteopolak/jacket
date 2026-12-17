#import "Basic";

make :: (name: string, factor: s64) -> string {
    return tprint("% :: (x: s64) -> s64 {\n    scaled := x * %;\n    return scaled + 1;\n}\n", name, factor);
}

#insert #run make("triple", 3);

result :: #run triple(14);

main :: () {
    print("%\n", result);
}
