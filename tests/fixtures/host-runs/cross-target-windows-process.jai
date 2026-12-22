// Starting a process takes a Windows machine: a compile elsewhere says so, naming the call,
// rather than handing the code a failure to mistake for the program's.
#if OS == .WINDOWS {
    Windows :: #import "Windows";

    #run {
        Windows.CreateProcessW(null, null, null, null, 0, 0, null, null, null, null);
    }
}

main :: () {}
