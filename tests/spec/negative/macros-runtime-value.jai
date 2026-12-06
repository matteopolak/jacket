// A macro cannot be stored in a variable.
#import "Basic";

mac :: (x: int) #expand {
    print("%\n", x);
}

main :: () {
    f := mac;
}
