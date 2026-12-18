// test: only(.LINUX, .MACOS)
#import "Basic";
#import "Extensions/System";

// The program goes on as `/bin/sh`, which prints its own line: nothing after the call runs.
main :: () {
    print("before\n");

    if !replace_process("/jacket-no-such-program") print("a missing program leaves this one running\n");

    replace_process("/bin/sh", "-c", "echo replaced by $0", "sh");
    print("not replaced\n");
}

//= stdout
//| before
//| a missing program leaves this one running
//| replaced by sh
//= stderr
