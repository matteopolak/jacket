Info :: struct {
    env: *Dict(*Text, *Text);
    count :: (self: *Info) -> *Dict {
        f: (obj: *void) -> *Dict #c_call = null;
        if f != null return f(self);
        return null;
    }
}
Dict :: struct (key: Type, value: Type) { size: int; }
Text :: struct { length: int; }
program_result :: () -> int {
    info: Info;
    g: (a: int) -> *Dict = null;
    if g != null return 2;
    if info.env != null return 1;
    return 17;
}
main :: () { exit(cast(s32) program_result()); }
#import "Basic";
