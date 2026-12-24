// Ours: the porting checks report a fixed array used as a pointer, whether it is named, a member, an element
// or a returned value, and leave real pointers alone.
#import "Basic";
#import "Compiler";
C :: #import "Check";

PROGRAM :: #string END
S :: struct { arr: [4] u8; data: *u8; }
global: [4] u8;
take :: (p: *u8) {}
make :: () -> [4] u8 { a: [4] u8; return a; }
main :: () {
    s: S; by_pointer := *s; grid: [2][4] u8; view: [] u8; p: *u8;
    p = global;
    p = s.arr;
    p = by_pointer.arr;
    p = grid[1];
    p = make();
    take(s.arr);
    p = view.data;
    p = s.data;
    p = *global[0];
    take(p);
}
END

#run {
    workspace := compiler_create_workspace("porting arrays");
    options := get_build_options(workspace);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, workspace);
    plugin := C.get_plugin();
    plugin.workspace = workspace;
    compiler_begin_intercept(workspace);
    add_build_string(PROGRAM, workspace);

    while true {
        message := compiler_wait_for_message();
        if !message break;

        if message.workspace == workspace {
            plugin.message(plugin, message);
            if message.kind == .COMPLETE break;
        }
    }

    compiler_end_intercept(workspace);
}

main :: () {}

//= stderr
//| <added string 1>:7:5: error: Check: fixed array used as a pointer in assignment
//| <added string 1>:8:5: error: Check: fixed array used as a pointer in assignment
//| <added string 1>:9:5: error: Check: fixed array used as a pointer in assignment
//| <added string 1>:10:5: error: Check: fixed array used as a pointer in assignment
//| <added string 1>:11:5: error: Check: fixed array used as a pointer in assignment
//| <added string 1>:12:10: error: Check: fixed array used as a pointer in a procedure call
