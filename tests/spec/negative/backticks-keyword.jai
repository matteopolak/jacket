// A backtick before a keyword that cannot be backticked is a parse error.
#import "Basic";

bad :: () #expand {
    `if true {}
}

main :: () {
    bad();
    print("done\n");
}
