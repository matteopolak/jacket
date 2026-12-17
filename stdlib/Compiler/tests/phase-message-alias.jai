#import "Basic";
C :: #import "Compiler";

main :: () {
    message: C.Message;
    message.kind = .PHASE;
    assert(message.kind == .COMPILATION_PHASE);
    message.kind = .COMPILATION_PHASE;
    assert(message.kind == .PHASE);
    print("ok\n");
}

// Ours: jaic's message kind aliases
//= stdout
//| ok
//= stderr
