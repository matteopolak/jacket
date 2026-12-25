// test: only(.WINDOWS) timeout(120)
// With asserts compiled out, the calls the module makes are still made: a command runs and its pipes are reset.
// Ours: found by review of the module.
#import "Basic"()(ENABLE_ASSERT = false);
P :: #import "Process";
System :: #import "System";

main :: () {
    for 1..3 {
        result, output := P.run_command("cmd.exe", "/c", "echo", "hi", capture_and_return_output = true);
        print("% %", result.exit_code, output);
    }

    // Looking a user up opens a registry key and gets memory to hand back.
    name, named := System.get_username();
    home, found := System.get_home_directory(name);

    print("% %\n", named, found && home.count > 0);
}

//= stdout
//| 0 hi
//| 0 hi
//| 0 hi
//| true true
