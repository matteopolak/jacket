// A nested procedure that looked a name up outside the block counts as a use of it in the block.
#import "Basic";

K :: 7;

const_k :: () #expand {
    `K :: 5;
}

main :: () {
    f :: () { print("%\n", K); }

    #run f();
    const_k();
    f();
}

// test.mode: "check-fail"
// test.diagnostic_contains: "`K` is used here"
