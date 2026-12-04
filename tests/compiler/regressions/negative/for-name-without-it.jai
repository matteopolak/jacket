// A loop that names the value, `for x: ...`, needs an iterator that declares `it`.
#import "Basic";

Count :: struct {
    limit: int;
}

for_expansion :: (count: *Count, body: Code, flags: For_Flags) #expand {
    for i: 0..count.limit - 1 {
        `it_index := i;
        #insert body;
    }
}

main :: () {
    total := 0;
    count: Count;
    count.limit = 3;
    for x: count total += x;

    print("%\n", total);
}
