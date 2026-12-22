// The files the standard library embeds while compiling (UI themes, GetRect's font) are read by
// the machine compiling, so a cross build does not depend on what that machine answers for the
// target.
#import "Basic";
UI :: #import "Extensions/UI";
#import "GetRect";

main :: () {
    print("%\n", UI.bundled_themes().count);
    print("%\n", type_of(ui_init));
}
