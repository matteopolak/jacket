#import "Basic";

Small :: enum u8 {
    A;
    B :: 300;
}

main :: () {
    s: Small;
    print("%\n", s);
}
