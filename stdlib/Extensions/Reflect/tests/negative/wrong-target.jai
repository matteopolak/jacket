// Ours: `@On` says where a note may go.
// test: compile_fail("`@Slider` on Settings.title: this note is for INTEGER | FLOAT only")
Reflect :: #import "Extensions/Reflect";
#import "Basic";

Slider :: struct {
    max: float; @Positional
} @On(NUMBER)
Settings :: struct {
    title: string; @Slider(1)
}

SLIDERS :: #run Reflect.member_notes(Settings, Slider);

main :: () {}
