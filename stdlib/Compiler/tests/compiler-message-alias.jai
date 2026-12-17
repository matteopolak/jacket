#import "Basic";
#import "Compiler";

main :: () {
    using Compiler_Message.Kind;

    message: Compiler_Message;
    message.kind = COMPLETE;
    assert(message.kind == Message.Kind.COMPLETE);

    pointer: *Message = *message;

    assert((cast(*Compiler_Message) pointer).kind == COMPLETE);

    complete: Compiler_Message_Complete;
    complete.kind = COMPLETE;
    complete.error_code = Completion_Error_Code.COMPILATION_FAILED;
    assert(complete.error_code != .NONE);
    assert((cast(*Message_Complete) *complete).error_code == .COMPILATION_FAILED);
    print("ok\n");
}

// Cites: [@kevinw/jai-shooter, first.jai:52], [@nafonso/netrix, build.jai:132], [@corruptmemory/jai-wayland, first.jai:295]
//= stdout
//| ok
//= stderr
