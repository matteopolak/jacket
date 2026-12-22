// A procedure of a `#run` block that ran already used the name in that block.
#import "Basic";

K :: 7;

const_k :: () #expand {
    `K :: 5;
}

#run {
    f :: () {
        print("%\n", K);
    }

    #run f();
    const_k();
}

main :: () {}

// test.mode: "check-fail"
// test.diagnostic_contains: "`K` is used here"
