// A macro's body is the file's own code: rules about how code is written read it.
#import "Basic";

mask :: () -> u32 #expand {
    assert(true);
    return 0xAbCd;;
}

main :: () {
    print("%\n", mask());
}
