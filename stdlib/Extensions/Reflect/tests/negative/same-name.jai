// Ours: two fields cannot go by one name.
// test: compile_fail("`Slider.maxStep` and `Slider.max_step` are the same name in a note")
Reflect :: #import "Extensions/Reflect";
#import "Basic";

Slider :: struct {
    maxStep: float;
    max_step: float;
}

Settings :: struct {
    title: string; @Slider
}

SLIDERS :: #run Reflect.member_notes(Settings, Slider);

main :: () {}
