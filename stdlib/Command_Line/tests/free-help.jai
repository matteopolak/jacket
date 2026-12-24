// Ours: only an option asks for help; a free argument that spells a trigger is collected.
#import "Basic";
C :: #import "Command_Line";

Options :: struct {
    count: int;
}

main :: () {
    ok, _, _, free_args := C.parse_arguments(Options, args = .["help", "?", "--", "-help"]);
    assert(ok && free_args.count == 3 && free_args[0] == "help" && free_args[2] == "-help");
    array_free(free_args);
    print("ok\n");
}

//= stdout
//| ok
