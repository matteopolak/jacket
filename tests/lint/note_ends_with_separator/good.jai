#import "Basic";

Settings :: struct {
    volume: s64; @Slider,0,100
    speed: s64; @tag
    height: s64;
    depth: s64; @range(1,64) @tag ;
    label: string; @"help, text;"
}

main :: () {
    s: Settings;
    print("%\n", s);
}

extra :: () {} @tag ;
