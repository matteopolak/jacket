// Two consecutive backticks have no meaning.
#import "Basic";

twice :: () #expand {
    ``total += 1;
}

main :: () {
    total := 0;
    twice();
    print("%\n", total);
}
