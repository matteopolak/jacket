// test: only(.LINUX)
// Ours: the size of each Dear ImGui declaration on the CPU it is compiled for.
// The declarations are the ones of the CPU they are compiled for: a record that holds a pointer has that CPU's size.
// The sizes are checked while compiling, so a check for another CPU (`jaic -check -target ...`) checks that CPU's declarations.
#import "Basic";
#import "ImGui";

// `ImVector` is two `s32` and a pointer.
#assert size_of(ImVector(s32)) == 8 + size_of(*void);
#assert size_of(ImVec2) == 8;

main :: () {
    print("ok\n");
}

//= stdout
//| ok
