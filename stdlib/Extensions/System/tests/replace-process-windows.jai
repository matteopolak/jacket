// test: only(.WINDOWS, mode = .NATIVE)
// Ours: replace_process on Windows
// Windows cannot replace a running program, so the new one runs as a child this one waits for and
// then ends with its exit code: a caller that restarts into a rebuilt program sees the same thing as on Unix.
// The program starts itself again as the "child".
#import "Basic";
#import "Extensions/System";

main :: () {
    args := get_command_line_arguments();

    if args.count > 1 && args[1] == "child" {
        print("child ran\n");
        exit(7);
    }

    print("before\n");

    if !replace_process("C:/jacket-no-such-program.exe") print("a missing program leaves this one running\n");

    replace_process(args[0], "child");
    print("not replaced\n");
}

//= exit 7
//= stdout
//| before
//| a missing program leaves this one running
//| child ran
//= stderr
