// No read/write/address request: merely importing a public storage alias.
Facade :: #import "Facade";

#assert type_of(Facade.state) == s32;
main :: () {}
// Ours: jaic's handling of #elsewhere storage re-exported through a module
