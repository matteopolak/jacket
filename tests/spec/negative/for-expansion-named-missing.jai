#import "Basic";

Bag :: struct {
    count: int;
}

for_expansion :: (b: *Bag, body: Code, flags: For_Flags) #expand {
    `it := b.count;
    #insert body;
}

main :: () {
    b: Bag;
    for: missing_expansion b print("%\n", it);
}
