// Ours: a field a note does not have is a compile error that names the member.
// test: compile_fail("`@Slider` on Settings.volume: unknown field `stp`, did you mean `step`?")
Reflect :: #import "Extensions/Reflect";
#import "Basic";

Slider :: struct {
    max: float; @Positional
    step: float;
}

Settings :: struct {
    volume: float; @Slider(1, stp=2)
}

SLIDERS :: #run Reflect.member_notes(Settings, Slider);

main :: () {}
