#import "Basic";

MASK :: 0xDeadbeef;

main :: () {
    a := 0xFFfF;
    b: u32 = 0xaBCDEF01;
    c := 0xFF_ee_dd;

    print("% % % %\n", MASK, a, b, c);
    print("%\n", shifted());
}

// A macro's body is read like any other.
shifted :: () -> u32 #expand {
    return 0xAbCd;
}
