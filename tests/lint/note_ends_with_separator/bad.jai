#import "Basic";

Settings :: struct {
    volume: s64; @Slider,
    depth: s64;
}

helper :: () {} @tag;

main :: () {
    s: Settings;
    helper();
    print("%\n", s);
}
