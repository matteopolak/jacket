// A name means one thing in a block: a macro cannot declare a constant the block already used.
#import "Basic";

K :: 7;

const_k :: () #expand {
    `K :: 5;
}

main :: () {
    print("%\n", K);
    const_k();
    print("%\n", K);
}

// test.mode: "check-fail"
// test.diagnostic_contains: "error[declared-after-outer-use]: `K` already means the outer declaration in this block"
