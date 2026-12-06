// A macro cannot be a runtime argument to a procedure.
#import "Basic";

mac :: (x: int) #expand {
    print("%\n", x);
}

takes :: (p: (int) -> ()) {
    p(1);
}

main :: () {
    takes(mac);
}
