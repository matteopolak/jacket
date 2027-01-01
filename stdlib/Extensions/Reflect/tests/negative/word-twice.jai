// Ours: a bare word has one meaning.
// test: compile_fail("`Slider`: the word `loud` is both the flag `loud` and a value of the positional `volume`")
Reflect :: #import "Extensions/Reflect";
#import "Basic";

Volume :: enum {
    quiet;
    loud;
}

Slider :: struct {
    volume: Volume; @Positional
    loud: bool;
}

Settings :: struct {
    title: string; @Slider
}

SLIDERS :: #run Reflect.member_notes(Settings, Slider);

main :: () {}
